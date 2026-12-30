//! Exports d'un programme d'interventions (AGD-309) : couverture en CSV et bilan annuel en PDF.
//!
//! Réservés aux responsables du programme et à qui le paramètre. Année scolaire courante (celle des classes).
//! Aucun nom d'élève ; ni idée de séance ni commentaire. Le bilan PDF ne nomme pas les intervenants.

use domain_eleve::csv_travail::cellule_csv;
use ent_pdf::{Align, Bloc, Colonne, Contenu, Gabarit, Ligne, Meta, Tableau};

use super::*;

/// Le positionnement actif d'une séance pour une classe.
fn actif(d: &ProgrammeDetail, seance: Uuid, classe: Uuid) -> Option<&PositionnementVue> {
    d.positionnements
        .iter()
        .find(|p| p.seance_id == seance && p.classe_id == classe && p.statut != "refuse")
}

/// Classes groupées par niveau, dans l'ordre des niveaux.
fn par_niveau(d: &ProgrammeDetail) -> Vec<(&OptionLibelle, Vec<&ClasseProgramme>)> {
    d.niveaux
        .iter()
        .map(|n| {
            (
                n,
                d.classes
                    .iter()
                    .filter(|c| c.niveau_id == n.id)
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, c)| !c.is_empty())
        .collect()
}

/// Une ligne par classe et par séance attendue, couverte ou non (séparateur `;`, UTF-8 avec BOM).
pub(crate) fn csv_couverture(d: &ProgrammeDetail) -> String {
    let mut s = String::from(
        "\u{feff}Niveau;Classe;Séance;Thème;Intervenant attendu;Intervenant;Statut;Date;Début;Fin;Lieu\r\n",
    );
    for (niveau, classes) in par_niveau(d) {
        for c in classes {
            for seance in d.seances.iter().filter(|x| x.niveau_id == niveau.id) {
                let p = actif(d, seance.id, c.id);
                let attendu = CONTRAINTES_SEANCE
                    .iter()
                    .find(|(code, _)| *code == seance.contrainte)
                    .map(|(_, l)| *l)
                    .unwrap_or_default();
                let statut = match p.map(|p| p.statut.as_str()) {
                    None => "Sans intervenant",
                    Some("valide") => "Validé",
                    Some("modifications_demandees") => "À modifier",
                    Some(_) => "Proposé",
                };
                let heure = |h: Option<NaiveTime>| {
                    h.map(|h| h.format("%H:%M").to_string()).unwrap_or_default()
                };
                let cellules = [
                    niveau.libelle.clone(),
                    c.libelle.clone(),
                    seance.rang.to_string(),
                    seance.theme.clone(),
                    attendu.to_string(),
                    p.map(|p| p.intervenant_nom.clone()).unwrap_or_default(),
                    statut.to_string(),
                    p.and_then(|p| p.jour)
                        .map(|j| j.format("%d/%m/%Y").to_string())
                        .unwrap_or_default(),
                    heure(p.and_then(|p| p.heure_debut)),
                    heure(p.and_then(|p| p.heure_fin)),
                    p.and_then(|p| p.lieu.clone()).unwrap_or_default(),
                ];
                s.push_str(
                    &cellules
                        .iter()
                        .map(|v| cellule_csv(v))
                        .collect::<Vec<_>>()
                        .join(";"),
                );
                s.push_str("\r\n");
            }
        }
    }
    s
}

/// (validées, en attente, attendues)
fn comptes(d: &ProgrammeDetail, classes: &[&ClasseProgramme]) -> (usize, usize, usize) {
    d.couverture
        .iter()
        .filter(|x| classes.iter().any(|c| c.id == x.classe_id))
        .fold((0, 0, 0), |t, x| {
            (t.0 + x.validees, t.1 + x.en_cours, t.2 + x.attendues)
        })
}

fn ligne_comptes(
    libelle: &str,
    (validees, attente, attendues): (usize, usize, usize),
) -> Vec<String> {
    vec![
        libelle.to_string(),
        attendues.to_string(),
        validees.to_string(),
        attente.to_string(),
        attendues.saturating_sub(validees + attente).to_string(),
    ]
}

pub(crate) fn contenu_bilan(d: &ProgrammeDetail, annee: &str, jour: NaiveDate) -> Contenu {
    let colonnes = |premiere: &str| {
        vec![
            Colonne::new(premiere, 3.0, Align::Gauche),
            Colonne::new("Attendues", 1.5, Align::Droite),
            Colonne::new("Validées", 1.5, Align::Droite),
            Colonne::new("En attente", 1.5, Align::Droite),
            Colonne::new("Sans intervenant", 2.0, Align::Droite),
        ]
    };
    let mut blocs = vec![Bloc::Paragraphe(
        "Couverture des séances prévues, par niveau et par classe. Une séance « validée » est planifiée et \
         acceptée par le programme : ce bilan n'atteste pas à lui seul qu'elle a eu lieu."
            .to_string(),
    )];
    let mut synthese = Tableau::new(colonnes("Niveau"));
    let mut details = Vec::new();
    for (niveau, classes) in par_niveau(d) {
        synthese.lignes.push(Ligne::new(ligne_comptes(
            &niveau.libelle,
            comptes(d, &classes),
        )));
        details.push(Bloc::SousTitre(niveau.libelle.clone()));
        details.push(Bloc::Liste(
            d.seances
                .iter()
                .filter(|s| s.niveau_id == niveau.id)
                .map(|s| {
                    let n = classes
                        .iter()
                        .filter(|c| actif(d, s.id, c.id).is_some_and(|p| p.statut == "valide"))
                        .count();
                    format!(
                        "Séance {} : {} (validée pour {n} classe(s) sur {})",
                        s.rang,
                        s.theme,
                        classes.len()
                    )
                })
                .collect(),
        ));
        let mut t = Tableau::new(colonnes("Classe"));
        for c in &classes {
            t.lignes
                .push(Ligne::new(ligne_comptes(&c.libelle, comptes(d, &[*c]))));
        }
        details.push(Bloc::Tableau(t));
    }
    if synthese.lignes.is_empty() {
        blocs.push(Bloc::Paragraphe(
            "Aucune classe de l'année courante n'est concernée par ce programme.".to_string(),
        ));
    } else {
        let toutes: Vec<&ClasseProgramme> = d.classes.iter().collect();
        synthese
            .lignes
            .push(Ligne::grasse(ligne_comptes("Total", comptes(d, &toutes))));
        blocs.push(Bloc::Tableau(synthese));
        blocs.extend(details);
    }
    Contenu {
        gabarit: Gabarit::Releve,
        titre: format!("Bilan annuel : {}", d.intitule),
        reference: Some(format!("Année scolaire {annee}")),
        lieu_date: Some(format!("Établi le {}.", jour.format("%d/%m/%Y"))),
        blocs,
        ..Contenu::default()
    }
}

impl PgEnt {
    async fn programme_a_exporter(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ProgrammeDetail, EntDbError> {
        let d = self.programme_lire(etab, user, role, id).await?;
        if !d.je_gere {
            return Err(EntDbError::Forbidden);
        }
        Ok(d)
    }

    pub async fn programme_couverture_csv(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        Ok(csv_couverture(
            &self.programme_a_exporter(etab, user, role, id).await?,
        ))
    }

    pub async fn programme_bilan_pdf(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let d = self.programme_a_exporter(etab, user, role, id).await?;
        let habillage = self.habillage_documents(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee: Option<(String,)> = sqlx::query_as(
            "SELECT libelle FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let annee = annee
            .map(|(a,)| a)
            .unwrap_or_else(|| "non définie".to_string());
        let contenu = contenu_bilan(&d, &annee, domain_eleve::horloge::jour_paris());
        let meta = Meta {
            titre: contenu.titre.clone(),
            ..Meta::default()
        };
        Ok(ent_pdf::rendre_document(meta, &habillage, &contenu))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_pdf::releve::{texte, verifier_structure};
    use ent_pdf::Habillage;

    fn detail() -> ProgrammeDetail {
        let (niveau, classe, seance) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        ProgrammeDetail {
            id: Uuid::new_v4(),
            intitule: "EVARS".into(),
            je_parametre: true,
            je_gere: true,
            responsables: vec![],
            niveaux: vec![OptionLibelle {
                id: niveau,
                libelle: "4e".into(),
            }],
            seances: vec![SeanceType {
                id: seance,
                niveau_id: niveau,
                niveau: "4e".into(),
                rang: 1,
                theme: "=HYPERLINK(\"x\")".into(),
                contrainte: "libre".into(),
            }],
            classes: vec![ClasseProgramme {
                id: classe,
                libelle: "4e B".into(),
                niveau_id: niveau,
            }],
            positionnements: vec![PositionnementVue {
                id: Uuid::new_v4(),
                seance_id: seance,
                classe_id: classe,
                intervenant_nom: "@Durand".into(),
                idee: Some("secret".into()),
                jour: None,
                heure_debut: None,
                heure_fin: None,
                lieu: None,
                statut: "valide".into(),
                commentaire: None,
                je_peux_modifier: true,
                je_peux_retirer: true,
            }],
            couverture: vec![CouvertureClasse {
                classe_id: classe,
                classe: "4e B".into(),
                validees: 1,
                en_cours: 0,
                attendues: 1,
            }],
        }
    }

    #[test]
    fn csv_formules_neutralisees_et_sans_idee() {
        let s = csv_couverture(&detail());
        assert!(s.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{s}");
        assert!(s.contains(";'@Durand;Validé;"), "{s}");
        assert!(!s.contains("secret"));
    }

    #[test]
    fn bilan_pdf_sans_nom_de_personne() {
        let c = contenu_bilan(
            &detail(),
            "2026-2027",
            NaiveDate::from_ymd_opt(2027, 6, 30).unwrap(),
        );
        let pdf = ent_pdf::rendre_document(Meta::default(), &Habillage::simple("Collège"), &c);
        verifier_structure(&pdf);
        let t = texte(&pdf);
        assert!(t.contains("4e B") && t.contains("2026-2027"), "{t}");
        assert!(!t.contains("Durand"), "{t}");
    }
}
