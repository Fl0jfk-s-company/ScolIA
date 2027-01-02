//! Contenu réglable des bulletins, par type de classe, et mise en page par les trames du socle 23
//! (`domain_eleve::bulletin_trame`).
//!
//! - Le type d'une classe se déduit de son niveau ; l'établissement peut le corriger à la main.
//! - Sans réglage enregistré, `ReglageBulletinDto::defaut` s'applique.
//! - La présentation est **figée** dans le contenu de chaque bulletin : ce qui n'est pas coché n'y entre pas, donc
//!   ni le PDF, ni les écrans, ni les applications ne le montrent.
//! - Droits : `bulletins.publier` (personnel) pour lire et modifier les réglages.

use std::collections::HashMap;

use chrono::NaiveDate;
use domain_eleve::bulletin_trame::{
    self as trame, Affichage, BulletinTrame, Enseignement, Etablissement, Exemplaire,
    IdentiteEleve, ParoleConseil, Resultat, Rubrique, StatsGroupe, StatutScolaire, Trame,
    VieScolaire,
};
use ent_auth::Action;
use ent_types::bulletin_reglages::{
    ClasseBulletinDto, EcranReglagesBulletinDto, EnregistrerReglagesBulletinBody,
    MatiereBulletinDto, PresentationBulletinDto, ReglageBulletinDto, TypeClasseBulletinBody,
    TYPES_CLASSE,
};
use ent_types::evaluations::{
    BilanCycleBulletinDto, BulletinContenuDto, BulletinLigneDto, ProjetBulletinDto,
    RubriquesBulletinDto, StageBulletinDto,
};
use uuid::Uuid;

use crate::evaluations::{db, introuvable, refus, texte_borne};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Déduit le type de classe du niveau (code ou libellé). Un niveau inconnu est rangé au collège : l'établissement
/// le corrige à la main sur l'écran des réglages.
pub(crate) fn type_classe_de_niveau(niveau: &str) -> &'static str {
    let n = niveau.trim().to_uppercase();
    if n.starts_with(['6', '5', '4', '3']) {
        return "college";
    }
    // Avant les chiffres du lycée : « 1BTS », « 2CAP » et « TPRO » commencent comme une première, une seconde, une terminale.
    let mots: Vec<&str> = n.split(|c: char| !c.is_alphanumeric()).collect();
    if n.contains("BTS")
        || n.contains("POST")
        || ["CPGE", "MPSI", "PCSI", "ECG", "DCG", "BUT"]
            .iter()
            .any(|p| n.starts_with(p))
    {
        return "post_bac";
    }
    if mots.iter().any(|m| {
        m.ends_with("PRO") || m.contains("CAP") || *m == "BEP" || m.starts_with("PROFESSIONNEL")
    }) {
        return "lycee_pro";
    }
    if n.starts_with(['2', '1', 'T']) || n.starts_with("SECONDE") || n.starts_with("PREM") {
        return "lycee_gt";
    }
    "college"
}

fn type_valide(t: &str) -> Result<&str, EntDbError> {
    TYPES_CLASSE
        .contains(&t)
        .then_some(t)
        .ok_or_else(|| refus("type de classe inconnu"))
}

#[derive(sqlx::FromRow)]
struct LigneReglage {
    sans_note: bool,
    regrouper_par_pole: bool,
    nom_professeur: bool,
    professeur_principal: bool,
    coefficients: bool,
    moyenne_classe: bool,
    min_max: bool,
    moyenne_generale: bool,
    moyenne_annuelle: bool,
    rang: bool,
    evolution: bool,
    absences: bool,
    retards: bool,
    appreciation_generale: bool,
    mentions: bool,
    mises_en_garde: bool,
    competences: bool,
    projets: bool,
    activites: bool,
    stages: bool,
    attestations: bool,
    accompagnements: bool,
    avis_orientation: String,
    signataire: String,
    phrase_pied: String,
}

impl PgEnt {
    pub(crate) async fn bul_type_classe(
        &self,
        etab: Uuid,
        classe_id: Uuid,
    ) -> Result<String, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let choisi: Option<String> = sqlx::query_scalar(
            "SELECT type_classe FROM ent_bul_reglage_classe WHERE etablissement_id = $1 AND classe_id = $2",
        )
        .bind(etab)
        .bind(classe_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(t) = choisi {
            return Ok(t);
        }
        let niveau: Option<String> = sqlx::query_scalar(
            "SELECT coalesce(n.code, c.niveau, c.code)
               FROM ent_classe c LEFT JOIN ent_niveau n ON n.id = c.niveau_id AND n.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(classe_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let n = niveau.ok_or_else(introuvable)?;
        Ok(type_classe_de_niveau(&n).to_string())
    }

    pub(crate) async fn bul_reglage(
        &self,
        etab: Uuid,
        type_classe: &str,
    ) -> Result<ReglageBulletinDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Option<LigneReglage> = sqlx::query_as(
            "SELECT sans_note, regrouper_par_pole, nom_professeur, professeur_principal, coefficients, moyenne_classe,
                    min_max, moyenne_generale, rang, evolution, absences, retards, appreciation_generale, mentions,
                    mises_en_garde, avis_orientation, signataire, phrase_pied,
                    competences, projets, stages, attestations, accompagnements, activites, moyenne_annuelle
               FROM ent_bul_reglage WHERE etablissement_id = $1 AND type_classe = $2",
        )
        .bind(etab)
        .bind(type_classe)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(match l {
            None => ReglageBulletinDto::defaut(type_classe),
            Some(l) => ReglageBulletinDto {
                type_classe: type_classe.to_string(),
                sans_note: l.sans_note,
                regrouper_par_pole: l.regrouper_par_pole,
                nom_professeur: l.nom_professeur,
                professeur_principal: l.professeur_principal,
                coefficients: l.coefficients,
                moyenne_classe: l.moyenne_classe,
                min_max: l.min_max,
                moyenne_generale: l.moyenne_generale,
                moyenne_annuelle: l.moyenne_annuelle,
                rang: l.rang,
                evolution: l.evolution,
                absences: l.absences,
                retards: l.retards,
                appreciation_generale: l.appreciation_generale,
                mentions: l.mentions,
                mises_en_garde: l.mises_en_garde,
                competences: l.competences,
                projets: l.projets,
                activites: l.activites,
                stages: l.stages,
                attestations: l.attestations,
                accompagnements: l.accompagnements,
                avis_orientation: l.avis_orientation,
                signataire: l.signataire,
                phrase_pied: l.phrase_pied,
            },
        })
    }

    /// Toutes les matières actives, avec leur choix pour ce type de classe.
    pub(crate) async fn bul_matieres(
        &self,
        etab: Uuid,
        type_classe: &str,
    ) -> Result<Vec<MatiereBulletinDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<(Uuid, String, Option<String>, Option<String>, Option<i32>)> = sqlx::query_as(
            "SELECT m.id, m.libelle, m.famille, r.affichage, r.ordre
               FROM ent_matiere m
               LEFT JOIN ent_bul_reglage_matiere r
                 ON r.etablissement_id = m.etablissement_id AND r.matiere_id = m.id AND r.type_classe = $2
              WHERE m.etablissement_id = $1 AND m.archivee_le IS NULL
              ORDER BY r.ordre NULLS LAST, m.libelle, m.id",
        )
        .bind(etab)
        .bind(type_classe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(matiere_id, libelle, pole, affichage, ordre)| MatiereBulletinDto {
                    matiere_id,
                    libelle,
                    pole: pole.filter(|p| !p.trim().is_empty()),
                    affichage: affichage.unwrap_or_else(|| "moyenne".into()),
                    ordre,
                },
            )
            .collect())
    }

    async fn bul_exiger_reglage(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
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

    pub async fn ecran_reglages_bulletin_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        type_classe: &str,
    ) -> Result<EcranReglagesBulletinDto, EntDbError> {
        self.bul_exiger_reglage(etab, acteur, role).await?;
        let t = type_valide(type_classe)?;
        let reglage = self.bul_reglage(etab, t).await?;
        let matieres = self.bul_matieres(etab, t).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
            "SELECT c.id, c.code, coalesce(n.code, c.niveau, c.code), r.type_classe
               FROM ent_classe c
               JOIN ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id
               LEFT JOIN ent_niveau n ON n.id = c.niveau_id AND n.etablissement_id = c.etablissement_id
               LEFT JOIN ent_bul_reglage_classe r ON r.etablissement_id = c.etablissement_id AND r.classe_id = c.id
              WHERE c.etablissement_id = $1 AND y.date_fin >= ent_aujourdhui_etab($1)
              ORDER BY c.code, c.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let classes = lignes
            .into_iter()
            .map(
                |(classe_id, code, niveau, choix)| ClasseBulletinDto {
                    classe_id,
                    code,
                    choisi: choix.is_some(),
                    type_classe: choix
                        .unwrap_or_else(|| type_classe_de_niveau(&niveau).to_string()),
                },
            )
            .collect();
        let alertes = alertes_reglage(&reglage, &matieres);
        Ok(EcranReglagesBulletinDto {
            reglage,
            matieres,
            classes,
            alertes,
        })
    }

    pub async fn enregistrer_reglages_bulletin_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &EnregistrerReglagesBulletinBody,
    ) -> Result<EcranReglagesBulletinDto, EntDbError> {
        self.bul_exiger_reglage(etab, acteur, role).await?;
        let r = valider(&body.reglage, &body.matieres)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_bul_reglage (etablissement_id, type_classe, sans_note, regrouper_par_pole, nom_professeur,
                    professeur_principal, coefficients, moyenne_classe, min_max, moyenne_generale, rang, evolution,
                    absences, retards, appreciation_generale, mentions, mises_en_garde, avis_orientation, signataire,
                    phrase_pied, modifie_par, competences, projets, stages, attestations, accompagnements, activites,
                    moyenne_annuelle)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28)
             ON CONFLICT (etablissement_id, type_classe) DO UPDATE SET
                    sans_note = EXCLUDED.sans_note, regrouper_par_pole = EXCLUDED.regrouper_par_pole,
                    nom_professeur = EXCLUDED.nom_professeur, professeur_principal = EXCLUDED.professeur_principal,
                    coefficients = EXCLUDED.coefficients, moyenne_classe = EXCLUDED.moyenne_classe,
                    min_max = EXCLUDED.min_max, moyenne_generale = EXCLUDED.moyenne_generale, rang = EXCLUDED.rang,
                    evolution = EXCLUDED.evolution, absences = EXCLUDED.absences, retards = EXCLUDED.retards,
                    appreciation_generale = EXCLUDED.appreciation_generale, mentions = EXCLUDED.mentions,
                    mises_en_garde = EXCLUDED.mises_en_garde, avis_orientation = EXCLUDED.avis_orientation,
                    signataire = EXCLUDED.signataire, phrase_pied = EXCLUDED.phrase_pied,
                    competences = EXCLUDED.competences, projets = EXCLUDED.projets, stages = EXCLUDED.stages,
                    attestations = EXCLUDED.attestations, accompagnements = EXCLUDED.accompagnements,
                    activites = EXCLUDED.activites, moyenne_annuelle = EXCLUDED.moyenne_annuelle,
                    version = ent_bul_reglage.version + 1, modifie_le = now(), modifie_par = EXCLUDED.modifie_par",
        )
        .bind(etab)
        .bind(&r.type_classe)
        .bind(r.sans_note)
        .bind(r.regrouper_par_pole)
        .bind(r.nom_professeur)
        .bind(r.professeur_principal)
        .bind(r.coefficients)
        .bind(r.moyenne_classe)
        .bind(r.min_max)
        .bind(r.moyenne_generale)
        .bind(r.rang)
        .bind(r.evolution)
        .bind(r.absences)
        .bind(r.retards)
        .bind(r.appreciation_generale)
        .bind(r.mentions)
        .bind(r.mises_en_garde)
        .bind(&r.avis_orientation)
        .bind(&r.signataire)
        .bind(&r.phrase_pied)
        .bind(acteur)
        .bind(r.competences)
        .bind(r.projets)
        .bind(r.stages)
        .bind(r.attestations)
        .bind(r.accompagnements)
        .bind(r.activites)
        .bind(r.moyenne_annuelle)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_bul_reglage_matiere WHERE etablissement_id = $1 AND type_classe = $2",
        )
        .bind(etab)
        .bind(&r.type_classe)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for m in &body.matieres {
            if m.affichage == "moyenne" && m.ordre.is_none() {
                continue;
            }
            let n = sqlx::query(
                "INSERT INTO ent_bul_reglage_matiere (etablissement_id, type_classe, matiere_id, affichage, ordre)
                 SELECT $1, $2, id, $4, $5 FROM ent_matiere WHERE etablissement_id = $1 AND id = $3",
            )
            .bind(etab)
            .bind(&r.type_classe)
            .bind(m.matiere_id)
            .bind(&m.affichage)
            .bind(m.ordre)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if n.rows_affected() == 0 {
                return Err(introuvable());
            }
        }
        tx.commit().await.map_err(db)?;
        self.ecran_reglages_bulletin_for_actor(etab, acteur, role, &r.type_classe)
            .await
    }

    pub async fn choisir_type_classe_bulletin_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &TypeClasseBulletinBody,
    ) -> Result<(), EntDbError> {
        self.bul_exiger_reglage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let existe: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM ent_classe WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(body.classe_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        existe.ok_or_else(introuvable)?;
        match &body.type_classe {
            Some(t) => {
                sqlx::query(
                    "INSERT INTO ent_bul_reglage_classe (etablissement_id, classe_id, type_classe) VALUES ($1,$2,$3)
                     ON CONFLICT (etablissement_id, classe_id) DO UPDATE SET type_classe = EXCLUDED.type_classe, modifie_le = now()",
                )
                .bind(etab)
                .bind(body.classe_id)
                .bind(type_valide(t)?)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            None => {
                sqlx::query("DELETE FROM ent_bul_reglage_classe WHERE etablissement_id = $1 AND classe_id = $2")
                    .bind(etab)
                    .bind(body.classe_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Aperçu PDF avec un élève **fictif** : rien n'est enregistré, aucune donnée d'élève n'est lue.
    pub async fn apercu_bulletin_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &EnregistrerReglagesBulletinBody,
    ) -> Result<Vec<u8>, EntDbError> {
        self.bul_exiger_reglage(etab, acteur, role).await?;
        let r = valider(&body.reglage, &body.matieres)?;
        let nom_etab = self.eva_nom_etablissement(etab).await?;
        // Libellés et pôles relus en base : l'aperçu n'imprime jamais un libellé envoyé par le navigateur.
        let choix: HashMap<Uuid, (String, Option<i32>)> = body
            .matieres
            .iter()
            .map(|m| (m.matiere_id, (m.affichage.clone(), m.ordre)))
            .collect();
        let mut matieres = self.bul_matieres(etab, &r.type_classe).await?;
        for m in &mut matieres {
            if let Some((a, o)) = choix.get(&m.matiere_id) {
                m.affichage = a.clone();
                m.ordre = *o;
            }
        }
        let contenu = contenu_fictif(&nom_etab, &r, &matieres);
        let habillage = self.habillage_documents(etab).await?;
        rendre(&contenu, Exemplaire::Famille, None, Some(&habillage))
            .map_err(|_| refus("aperçu impossible : gardez au moins une matière affichée"))
    }
}

fn valider(
    r: &ReglageBulletinDto,
    matieres: &[MatiereBulletinDto],
) -> Result<ReglageBulletinDto, EntDbError> {
    type_valide(&r.type_classe)?;
    if !matches!(
        r.avis_orientation.as_str(),
        "jamais" | "derniere" | "toutes"
    ) {
        return Err(refus("choix d'avis d'orientation inconnu"));
    }
    if matieres.len() > 500
        || matieres.iter().any(|m| {
            !matches!(m.affichage.as_str(), "moyenne" | "sans_moyenne" | "masquee")
                || m.ordre.is_some_and(|o| !(0..=999).contains(&o))
        })
    {
        return Err(refus("choix de matière invalide"));
    }
    let mut r = r.clone();
    r.signataire = texte_borne(&r.signataire, 200)?.replace('\n', " ");
    r.phrase_pied = texte_borne(&r.phrase_pied, 200)?.replace('\n', " ");
    Ok(r)
}

/// Ce que l'établissement doit savoir avant de générer.
pub(crate) fn alertes_reglage(
    r: &ReglageBulletinDto,
    matieres: &[MatiereBulletinDto],
) -> Vec<String> {
    let mut a = Vec::new();
    if r.sans_note || !r.moyenne_generale {
        return a;
    }
    let masquees: Vec<&str> = matieres
        .iter()
        .filter(|m| m.affichage != "moyenne")
        .map(|m| m.libelle.as_str())
        .collect();
    if !masquees.is_empty() {
        a.push(format!(
            "La moyenne générale compte aussi les matières dont la moyenne n'est pas affichée : {}.",
            masquees.join(", ")
        ));
    }
    a
}

/// Trie les lignes selon le réglage : ordre choisi, puis pôle (si regroupé), puis libellé.
pub(crate) fn ordonner(lignes: &mut [(Option<i32>, BulletinLigneDto)], regrouper: bool) {
    lignes.sort_by(|a, b| {
        let cle = |x: &(Option<i32>, BulletinLigneDto)| {
            (
                x.0.unwrap_or(1000),
                if regrouper {
                    x.1.regroupement.clone().unwrap_or_default()
                } else {
                    String::new()
                },
                x.1.matiere.clone(),
            )
        };
        cle(a).cmp(&cle(b))
    });
}

fn contenu_fictif(
    etab: &str,
    r: &ReglageBulletinDto,
    matieres: &[MatiereBulletinDto],
) -> BulletinContenuDto {
    let exemples = [14.5, 11.0, 16.0, 9.5, 13.0, 12.5];
    let mut lignes: Vec<(Option<i32>, BulletinLigneDto)> = matieres
        .iter()
        .filter(|m| m.affichage != "masquee")
        .take(12)
        .enumerate()
        .map(|(i, m)| {
            let note = exemples[i % exemples.len()];
            let montre = m.affichage == "moyenne" && !r.sans_note;
            (
                m.ordre,
                BulletinLigneDto {
                    matiere: m.libelle.clone(),
                    coef: 2.0,
                    moyenne: montre.then_some(note),
                    moyenne_annuelle: (montre && r.moyenne_annuelle).then_some(note - 0.4),
                    moyenne_classe: (montre && r.moyenne_classe).then_some(12.4),
                    min: (montre && r.min_max).then_some(5.0),
                    max: (montre && r.min_max).then_some(18.5),
                    appreciation: Some("Exemple d'appréciation du professeur.".into()),
                    professeur: r.nom_professeur.then(|| "M. Exemple".to_string()),
                    regroupement: Some(groupe_de(r.regrouper_par_pole, &m.pole)),
                    elements: if r.competences {
                        vec!["Exemple d'élément travaillé".into()]
                    } else {
                        vec![]
                    },
                    synthese: r.competences.then(|| "Maîtrise satisfaisante".to_string()),
                    evolution: (montre && r.evolution).then_some(if i % 2 == 0 {
                        0.5
                    } else {
                        -0.8
                    }),
                },
            )
        })
        .collect();
    ordonner(&mut lignes, r.regrouper_par_pole);
    let chiffres = !r.sans_note;
    BulletinContenuDto {
        etablissement: etab.to_string(),
        eleve_nom: "Exemple".into(),
        eleve_prenom: "Camille".into(),
        classe: "Classe d'exemple".into(),
        periode_code: "T1".into(),
        periode_libelle: "1er trimestre".into(),
        date_debut: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap_or_default(),
        date_fin: NaiveDate::from_ymd_opt(2026, 11, 30).unwrap_or_default(),
        arrondi: "dixieme".into(),
        lignes: lignes.into_iter().map(|(_, l)| l).collect(),
        moyenne_generale: (chiffres && r.moyenne_generale).then_some(12.9),
        moyenne_generale_classe: (chiffres && r.moyenne_generale && r.moyenne_classe)
            .then_some(12.1),
        appreciation_generale: r
            .appreciation_generale
            .then(|| "Exemple d'appréciation générale.".into()),
        conseil: Some(ent_types::evaluations::BulletinConseilDto {
            appreciation: String::new(),
            mention: r.mentions.then(|| "encouragements".to_string()),
            decision_code: None,
            avis_orientation: (r.avis_orientation == "toutes").then(|| "Exemple d'avis.".into()),
        }),
        absences: if r.absences { 3 } else { 0 },
        absences_non_justifiees: if r.absences { 1 } else { 0 },
        retards: if r.retards { 2 } else { 0 },
        version: 1,
        motif: None,
        rubriques: rubriques_fictives(r),
        presentation: Some(PresentationBulletinDto {
            type_classe: r.type_classe.clone(),
            sans_note: r.sans_note,
            coefficients: chiffres && r.coefficients,
            moyenne_classe: chiffres && r.moyenne_classe,
            min_max: chiffres && r.min_max,
            moyenne_generale: chiffres && r.moyenne_generale,
            evolution: chiffres && r.evolution,
            absences: r.absences,
            retards: r.retards,
            appreciation_generale: r.appreciation_generale,
            rang: (chiffres && r.rang).then_some(8),
            effectif_classe: (chiffres && r.rang).then_some(27),
            moyenne_annuelle: (chiffres && r.moyenne_generale && r.moyenne_annuelle).then_some(12.6),
            evolution_generale: (chiffres && r.evolution).then_some(0.3),
            professeur_principal: r.professeur_principal.then(|| "Mme Modèle".to_string()),
            signataire: Some(r.signataire.clone()).filter(|s| !s.is_empty()),
            phrase_pied: Some(r.phrase_pied.clone()).filter(|s| !s.is_empty()),
        }),
    }
}

/// Exemple de chaque rubrique cochée, pour l'aperçu.
fn rubriques_fictives(r: &ReglageBulletinDto) -> RubriquesBulletinDto {
    let jour = |m, j| NaiveDate::from_ymd_opt(2026, m, j).unwrap_or_default();
    RubriquesBulletinDto {
        projets: r
            .projets
            .then(|| ProjetBulletinDto {
                genre: "EPI".into(),
                intitule: "Exemple de projet".into(),
            })
            .into_iter()
            .chain(r.activites.then(|| ProjetBulletinDto {
                genre: "Activité".into(),
                intitule: "Exemple de club".into(),
            }))
            .collect(),
        stages: r
            .stages
            .then(|| StageBulletinDto {
                du: jour(11, 9),
                au: jour(11, 13),
                lieu: "Entreprise d'exemple".into(),
            })
            .into_iter()
            .collect(),
        attestations: r
            .attestations
            .then(|| "Exemple d'attestation".to_string())
            .into_iter()
            .collect(),
        accompagnements: r
            .accompagnements
            .then(|| "Plan d'accompagnement personnalisé (PAP)".to_string())
            .into_iter()
            .collect(),
        bilan_cycle: (r.competences && r.type_classe == "college").then(|| BilanCycleBulletinDto {
            cycle: "cycle 4".into(),
            domaines: vec![(
                "Les méthodes et outils pour apprendre".into(),
                "Maîtrise satisfaisante".into(),
            )],
        }),
    }
}

/// Titre du groupe de matières : le pôle si le regroupement est coché.
pub(crate) fn groupe_de(regrouper: bool, pole: &Option<String>) -> String {
    pole.clone()
        .filter(|_| regrouper)
        .unwrap_or_else(|| "Enseignements".into())
}

/// Code de l'ancien conseil, ou libellés déjà en clair du conseil du socle 23 (rendus tels quels).
pub(crate) fn libelle_mention(m: &str) -> &str {
    match m {
        "felicitations" => "Félicitations",
        "complement" => "Compliments",
        "encouragements" => "Encouragements",
        // Les anciens codes « avertissement_* » des bulletins déjà générés (immuables) sont
        // relus comme des mises en garde (R. 511-13 : l'avertissement est une sanction).
        "mise_en_garde_travail" | "avertissement_travail" => "Mise en garde (travail)",
        "mise_en_garde_conduite" | "avertissement_conduite" => "Mise en garde (conduite)",
        "aucune" => "",
        autre => autre,
    }
}

pub(crate) fn libelle_decision(d: &str) -> &'static str {
    match d {
        "passage" => "Passage",
        "redoublement" => "Redoublement",
        "orientation" => "Orientation",
        "reserve" => "Décision réservée",
        _ => "",
    }
}

/// Contenu figé → trame → PDF. Erreur : le modèle est refusé (aucune matière, texte trop long).
/// Modèle de la trame pour un bulletin figé, habillé (impression groupée).
pub(crate) fn modele_habille(
    c: &BulletinContenuDto,
    mention: Option<&str>,
    habillage: Option<&ent_pdf::Habillage>,
) -> BulletinTrame {
    let mut m = vers_trame(c, mention);
    m.etablissement.habillage = habillage.cloned();
    m
}

pub(crate) fn rendre(
    c: &BulletinContenuDto,
    exemplaire: Exemplaire,
    mention: Option<&str>,
    habillage: Option<&ent_pdf::Habillage>,
) -> Result<Vec<u8>, Vec<trame::ErreurTrame>> {
    let mut m = vers_trame(c, mention);
    m.etablissement.habillage = habillage.cloned();
    trame::rendre(&m, exemplaire).map(|r| r.pdf)
}

fn vers_trame(c: &BulletinContenuDto, mention: Option<&str>) -> BulletinTrame {
    let p = c.presentation.as_ref();
    let type_classe = p.map(|p| p.type_classe.as_str()).unwrap_or("college");
    let sans_note = p.is_some_and(|p| p.sans_note);
    let t = match type_classe {
        _ if sans_note => Trame::SansNote,
        "lycee_gt" | "post_bac" => Trame::LyceeGeneralTechno,
        "lycee_pro" => Trame::LyceePro,
        _ => Trame::College,
    };
    let affichage = p.map_or_else(
        || Affichage::pour(t),
        |p| Affichage {
            coefficient: p.coefficients,
            moyenne_classe: p.moyenne_classe,
            min_max: p.min_max,
            evolution: p.evolution,
        },
    );
    let enseignements = c
        .lignes
        .iter()
        .map(|l| Enseignement {
            libelle: l.matiere.clone(),
            rubrique: Rubrique::Tronc,
            coefficient: Some(l.coef),
            resultat: l.moyenne.map_or(Resultat::SansMoyenne, Resultat::Moyenne),
            // Les statistiques arrivent déjà filtrées par les règles de l'établissement (seuil d'effectif) : le
            // plancher de la trame est donc satisfait quand elles sont présentes.
            groupe: (l.moyenne_classe.is_some() || l.min.is_some()).then_some(StatsGroupe {
                effectif: trame::SEUIL_STATS_GROUPE,
                moyenne: l.moyenne_classe,
                min: l.min,
                max: l.max,
            }),
            appreciation: l.appreciation.clone(),
            elements_programme: l.elements.clone(),
            synthese_competences: l.synthese.clone(),
            evaluations_non_rendues: None,
            professeur: l.professeur.clone(),
            regroupement: l.regroupement.clone(),
            evolution: l.evolution,
            moyenne_annuelle: l.moyenne_annuelle,
        })
        .collect();
    let conseil = c.conseil.as_ref().map(|cs| ParoleConseil {
        appreciation_generale: {
            let v: Vec<&str> = c
                .appreciation_generale
                .iter()
                .map(String::as_str)
                .chain((!cs.appreciation.is_empty()).then_some(cs.appreciation.as_str()))
                .collect();
            (!v.is_empty()).then(|| v.join("\n"))
        },
        mentions: cs
            .mention
            .as_deref()
            .map(libelle_mention)
            .filter(|s| !s.is_empty())
            .map(|s| vec![s.to_string()])
            .unwrap_or_default(),
        rappel_avis_examen: None,
        decision: cs
            .decision_code
            .as_deref()
            .map(libelle_decision)
            .filter(|s| !s.is_empty())
            .map(String::from),
        avis_orientation: cs.avis_orientation.clone(),
    });
    // Sans conseil tenu, l'appréciation générale s'imprime quand même.
    let conseil = conseil.or_else(|| {
        c.appreciation_generale.clone().map(|a| ParoleConseil {
            appreciation_generale: Some(a),
            mentions: vec![],
            rappel_avis_examen: None,
            decision: None,
            avis_orientation: None,
        })
    });
    let vie = p.filter(|p| p.absences || p.retards).map(|p| VieScolaire {
        demi_journees_justifiees: u32::try_from((c.absences - c.absences_non_justifiees).max(0))
            .unwrap_or(0),
        demi_journees_non_justifiees: u32::try_from(c.absences_non_justifiees.max(0)).unwrap_or(0),
        retards: u32::try_from(c.retards.max(0)).unwrap_or(0),
        appreciation_cpe: None,
        montrer_absences: p.absences,
        montrer_retards: p.retards,
    });
    let annee = {
        use chrono::Datelike;
        let debut = if c.date_debut.month() >= 8 {
            c.date_debut.year()
        } else {
            c.date_debut.year() - 1
        };
        format!("{debut}-{}", debut + 1)
    };
    BulletinTrame {
        trame: t,
        etablissement: Etablissement {
            nom: c.etablissement.clone(),
            adresse: vec![],
            coordonnees: None,
            signataire: p.and_then(|p| p.signataire.clone()),
            logo_jpeg: None,
            // Posé par `rendre` : l'identité des documents (style, couleur, logo, coordonnées).
            habillage: None,
        },
        eleve: IdentiteEleve {
            prenom_etat_civil: c.eleve_prenom.clone(),
            prenom_usage: None,
            nom: c.eleve_nom.clone(),
            classe: c.classe.clone(),
            statut: StatutScolaire::Scolaire,
        },
        annee_scolaire: annee,
        periode: c.periode_libelle.clone(),
        date_edition: c.date_fin,
        version: u32::try_from(c.version.max(0)).unwrap_or(0),
        enseignements,
        vie_scolaire: vie,
        projets: c
            .rubriques
            .projets
            .iter()
            .map(|p| trame::Projet {
                genre: p.genre.clone(),
                intitule: p.intitule.clone(),
                appreciation: None,
            })
            .collect(),
        pfmp: c
            .rubriques
            .stages
            .iter()
            .map(|s| trame::Pfmp {
                du: s.du,
                au: s.au,
                lieu: s.lieu.clone(),
                appreciation_tuteur: None,
            })
            .collect(),
        accompagnements: c.rubriques.accompagnements.clone(),
        // Seul un bilan validé est figé dans le contenu : il vaut visa.
        bilan_cycle: c.rubriques.bilan_cycle.as_ref().map(|b| trame::BilanCycle {
            cycle: b.cycle.clone(),
            domaines: b.domaines.clone(),
            vise: true,
        }),
        attestations: c.rubriques.attestations.clone(),
        conseil,
        moyenne_generale: c.moyenne_generale,
        moyenne_generale_annuelle: p.and_then(|p| p.moyenne_annuelle),
        affichage,
        moyenne_generale_classe: c.moyenne_generale_classe,
        evolution_generale: p.and_then(|p| p.evolution_generale),
        rang: p.and_then(|p| p.rang.zip(p.effectif_classe)),
        professeur_principal: p.and_then(|p| p.professeur_principal.clone()),
        phrase_pied: p.and_then(|p| p.phrase_pied.clone()),
        mention_document: mention.map(String::from),
        motif_version: c.motif.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_de_classe_deduit_du_niveau() {
        for (n, t) in [
            ("6E", "college"),
            ("3EME", "college"),
            ("3 PREPA METIERS", "college"),
            ("2NDE", "lycee_gt"),
            ("TLE", "lycee_gt"),
            ("2NDE PRO", "lycee_pro"),
            ("CAP2", "lycee_pro"),
            ("1ERE BAC PRO", "lycee_pro"),
            ("2PRO", "lycee_pro"),
            ("TBACPRO", "lycee_pro"),
            ("1CAP", "lycee_pro"),
            ("BTS1", "post_bac"),
            ("2BTS", "post_bac"),
            ("MPSI", "post_bac"),
        ] {
            assert_eq!(type_classe_de_niveau(n), t, "{n}");
        }
    }

    /// 21 V2 : la case « Moyenne de l'année » se lit sur le PDF de la trame, par matière et en générale.
    #[test]
    fn la_moyenne_de_l_annee_s_imprime_selon_la_case() {
        let matiere = MatiereBulletinDto {
            matiere_id: Uuid::nil(),
            libelle: "Latin".into(),
            pole: None,
            affichage: "moyenne".into(),
            ordre: None,
        };
        let texte = |r: &ReglageBulletinDto| {
            let c = contenu_fictif("Collège", r, std::slice::from_ref(&matiere));
            let pdf = rendre(&c, Exemplaire::Famille, None, None).expect("rendu par la trame");
            ent_pdf::releve::texte_des_pages(&pdf).join("\n")
        };
        let mut r = ReglageBulletinDto::defaut("college");
        let coche = texte(&r);
        for attendu in ["Année", "14,1", "Moyenne de l'année", "12,6"] {
            assert!(coche.contains(attendu), "{attendu} absent : {coche}");
        }
        r.moyenne_annuelle = false;
        let decoche = texte(&r);
        for absent in ["Année", "14,1", "Moyenne de l'année", "12,6"] {
            assert!(!decoche.contains(absent), "{absent} présent : {decoche}");
        }
        r.moyenne_annuelle = true;
        r.sans_note = true;
        assert!(!texte(&r).contains("Moyenne de l'année"), "jamais sur un bulletin sans note");
    }

    #[test]
    fn alerte_quand_une_matiere_masquee_compte_dans_la_moyenne() {
        let m = MatiereBulletinDto {
            matiere_id: Uuid::nil(),
            libelle: "Latin".into(),
            pole: None,
            affichage: "masquee".into(),
            ordre: None,
        };
        let mut r = ReglageBulletinDto::defaut("college");
        assert!(alertes_reglage(&r, std::slice::from_ref(&m))[0].contains("Latin"));
        r.moyenne_generale = false;
        assert!(alertes_reglage(&r, &[m]).is_empty());
    }
}
