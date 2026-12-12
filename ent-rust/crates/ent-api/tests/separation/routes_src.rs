//! Inventaire des routes du routeur, extrait du **source** de `routes.rs`
//! (lecture seule, à la compilation) : la liste suit donc automatiquement les
//! routes ajoutées ; un test échoue si une route nouvelle répond sans session.

#[derive(Debug, Clone)]
pub struct RouteDecl {
    pub chemin: String,
    pub methode: &'static str,
    pub handler: String,
}

const METHODES: [(&str, &str); 5] = [
    ("get(", "GET"),
    ("post(", "POST"),
    ("put(", "PUT"),
    ("delete(", "DELETE"),
    ("patch(", "PATCH"),
];

/// Toutes les sources qui déclarent des routes (routeurs fusionnés par
/// `routes.rs` : cahier, communication_s28, dossier, edt_s2, évaluations, finances, inscriptions, santé, référentiel, référentiel S2-2, rôles,
/// vie scolaire, personnels, services d'enseignement). Une nouvelle source de routes doit être ajoutée ici (le test d'inventaire compare avec les fichiers de `src/`).
pub const SOURCES: &[&str] = &[
    include_str!("../../src/routes.rs"),
    include_str!("../../src/materiel.rs"),
    include_str!("../../src/messagerie_m3.rs"),
    include_str!("../../src/messagerie_m2_m4.rs"),
    include_str!("../../src/comptabilite.rs"),
    include_str!("../../src/competences_c1.rs"),
    include_str!("../../src/competences_c2.rs"),
    include_str!("../../src/competences_c7.rs"),
    include_str!("../../src/bourses_b0.rs"),
    include_str!("../../src/competences_c3.rs"),
    include_str!("../../src/cahier.rs"),
    include_str!("../../src/cahier_c3.rs"),
    include_str!("../../src/cahier_c4.rs"),
    include_str!("../../src/cahier_c5.rs"),
    include_str!("../../src/cahier_c6.rs"),
    include_str!("../../src/cahier_c7.rs"),
    include_str!("../../src/cahier_c8.rs"),
    include_str!("../../src/cahier_c9.rs"),
    include_str!("../../src/cahier_c10.rs"),
    include_str!("../../src/dossier.rs"),
    include_str!("../../src/finances.rs"),
    include_str!("../../src/finances_comptes.rs"),
    include_str!("../../src/finances_grilles.rs"),
    include_str!("../../src/inscriptions.rs"),
    include_str!("../../src/inscriptions_decisions.rs"),
    include_str!("../../src/inscriptions_pieces.rs"),
    include_str!("../../src/referentiel.rs"),
    include_str!("../../src/referentiel_s2.rs"),
    include_str!("../../src/roles.rs"),
    include_str!("../../src/vie_scolaire.rs"),
    include_str!("../../src/portail.rs"),
    include_str!("../../src/afaire.rs"),
    include_str!("../../src/recherche.rs"),
    include_str!("../../src/demandes.rs"),
    include_str!("../../src/edt_s2.rs"),
    include_str!("../../src/edt_t5.rs"),
    include_str!("../../src/evaluations.rs"),
    include_str!("../../src/evaluations_v3.rs"),
    include_str!("../../src/evaluations_v4.rs"),
    include_str!("../../src/evaluations_v4b.rs"),
    include_str!("../../src/evaluations_v5.rs"),
    include_str!("../../src/evaluations_v14.rs"),
    include_str!("../../src/evaluations_v6.rs"),
    include_str!("../../src/evaluations_v7.rs"),
    include_str!("../../src/evaluations_v8.rs"),
    include_str!("../../src/evaluations_v10.rs"),
    include_str!("../../src/evaluations_v11.rs"),
    include_str!("../../src/evaluations_v3f.rs"),
    include_str!("../../src/evaluations_v16.rs"),
    include_str!("../../src/evaluations_v15.rs"),
    include_str!("../../src/communication_s28.rs"),
    include_str!("../../src/sante.rs"),
    include_str!("../../src/sante_s1.rs"),
    include_str!("../../src/sante_s2.rs"),
    include_str!("../../src/sante_s2b.rs"),
    include_str!("../../src/sante_s2c.rs"),
    include_str!("../../src/sante_s3.rs"),
    include_str!("../../src/sante_s4.rs"),
    include_str!("../../src/sante_s7.rs"),
    include_str!("../../src/inclusion_in1.rs"),
    include_str!("../../src/inclusion_in2.rs"),
    include_str!("../../src/inclusion_in2b.rs"),
    include_str!("../../src/inclusion_in3b.rs"),
    include_str!("../../src/inclusion_in4a.rs"),
    include_str!("../../src/inclusion_in5a.rs"),
    include_str!("../../src/inclusion_in5b.rs"),
    include_str!("../../src/inclusion_in6.rs"),
    include_str!("../../src/inclusion_in7a.rs"),
    include_str!("../../src/inclusion_in7b.rs"),
    include_str!("../../src/inclusion_in8a.rs"),
    include_str!("../../src/inclusion_in8d.rs"),
    include_str!("../../src/inclusion_in9.rs"),
    include_str!("../../src/inclusion_in11a.rs"),
    include_str!("../../src/inclusion_in11b.rs"),
    include_str!("../../src/eleve_propositions.rs"),
    include_str!("../../src/eleve_fusion.rs"),
    include_str!("../../src/eleve_protection.rs"),
    include_str!("../../src/eleve_synthese.rs"),
    include_str!("../../src/personnels.rs"),
    include_str!("../../src/personnels_missions.rs"),
    include_str!("../../src/personnels_equipes.rs"),
    include_str!("../../src/personnels_delegations.rs"),
    include_str!("../../src/personnels_depart.rs"),
    include_str!("../../src/personnels_repartition.rs"),
    include_str!("../../src/personnels_export.rs"),
    include_str!("../../src/personnels_revue.rs"),
    include_str!("../../src/absences_personnels.rs"),
    include_str!("../../src/absences_personnels_pieces.rs"),
    include_str!("../../src/absences_personnels_impact.rs"),
    include_str!("../../src/absences_personnels_reponse.rs"),
    include_str!("../../src/absences_personnels_suppleance.rs"),
    include_str!("../../src/absences_personnels_rcd.rs"),
    include_str!("../../src/absences_personnels_heures.rs"),
    include_str!("../../src/absences_personnels_rattrapages.rs"),
    include_str!("../../src/absences_personnels_greves.rs"),
    include_str!("../../src/stages.rs"),
    include_str!("../../src/personnels_services.rs"),
    include_str!("../../src/structure.rs"),
    include_str!("../../src/structure_offre.rs"),
    include_str!("../../src/structure_calendrier.rs"),
    include_str!("../../src/structure_periodes.rs"),
    include_str!("../../src/structure_cours.rs"),
    include_str!("../../src/structure_groupes.rs"),
    include_str!("../../src/voyages.rs"),
    include_str!("../../src/agenda.rs"),
    include_str!("../../src/internat.rs"),
    include_str!("../../src/internat_nuit.rs"),
    include_str!("../../src/internat_sorties.rs"),
    include_str!("../../src/internat_vie.rs"),
    include_str!("../../src/internat_securite.rs"),
    include_str!("../../src/accueil.rs"),
    include_str!("../../src/visio.rs"),
    include_str!("../../src/documents_courrier.rs"),
    include_str!("../../src/documents_coffre.rs"),
    include_str!("../../src/internat_rentree.rs"),
    include_str!("../../src/voyages_achats.rs"),
    include_str!("../../src/voyages_v0d.rs"),
    include_str!("../../src/voyages_v1.rs"),
    include_str!("../../src/voyages_argent.rs"),
    include_str!("../../src/assiduite.rs"),
    include_str!("../../src/assiduite_familles.rs"),
    include_str!("../../src/discipline.rs"),
    include_str!("../../src/discipline_d2.rs"),
    include_str!("../../src/discipline_d3.rs"),
    include_str!("../../src/discipline_d4.rs"),
    include_str!("../../src/discipline_d7.rs"),
    include_str!("../../src/discipline_d5.rs"),
    include_str!("../../src/discipline_d8.rs"),
    include_str!("../../src/discipline_d9.rs"),
    include_str!("../../src/examens_ex1.rs"),
    include_str!("../../src/examens_ex2.rs"),
    include_str!("../../src/examens_ex3.rs"),
    include_str!("../../src/examens_ex4.rs"),
    include_str!("../../src/examens_ex5.rs"),
    include_str!("../../src/examens_ex6.rs"),
    include_str!("../../src/examens_ex7.rs"),
    include_str!("../../src/examens_ex8.rs"),
    include_str!("../../src/examens_ex11.rs"),
    include_str!("../../src/examens_ex10.rs"),
    include_str!("../../src/examens_ex9.rs"),
    include_str!("../../src/examens_ex12.rs"),
    include_str!("../../src/orientation_or1.rs"),
    include_str!("../../src/orientation_or2.rs"),
    include_str!("../../src/orientation_or3.rs"),
    include_str!("../../src/orientation_or4.rs"),
    include_str!("../../src/orientation_or5.rs"),
    include_str!("../../src/orientation_or7.rs"),
    include_str!("../../src/orientation_or8.rs"),
    include_str!("../../src/orientation_or9.rs"),
    include_str!("../../src/orientation_or10.rs"),
    include_str!("../../src/discipline_d10.rs"),
    include_str!("../../src/discipline_d13.rs"),
    include_str!("../../src/assiduite_verification.rs"),
    include_str!("../../src/assiduite_tableau.rs"),
    include_str!("../../src/documents_verif.rs"),
    include_str!("../../src/accords_s18.rs"),
    include_str!("../../src/espaces.rs"),
    include_str!("../../src/formulaires_s18.rs"),
    include_str!("../../src/mobile_labo.rs"),
    include_str!("../../src/mobile_domaines.rs"),
    include_str!("../../src/rgpd_droits.rs"),
    include_str!("../../src/rgpd_extrait.rs"),
    include_str!("../../src/acces_traces.rs"),
    include_str!("../../src/rgpd_violations.rs"),
];

/// Fichiers de `src/` contenant `.route(` : doit être couvert par `SOURCES`.
pub const NOMS_SOURCES: &[&str] = &[
    "routes.rs",
    "comptabilite.rs",
    "competences_c1.rs",
    "competences_c2.rs",
    "competences_c7.rs",
    "bourses_b0.rs",
    "competences_c3.rs",
    "cahier.rs",
    "cahier_c3.rs",
    "cahier_c4.rs",
    "cahier_c5.rs",
    "cahier_c6.rs",
    "cahier_c7.rs",
    "cahier_c8.rs",
    "cahier_c9.rs",
    "cahier_c10.rs",
    "dossier.rs",
    "finances.rs",
    "finances_comptes.rs",
    "finances_grilles.rs",
    "inscriptions.rs",
    "inscriptions_decisions.rs",
    "inscriptions_pieces.rs",
    "referentiel.rs",
    "referentiel_s2.rs",
    "roles.rs",
    "vie_scolaire.rs",
    "portail.rs",
    "afaire.rs",
    "recherche.rs",
    "demandes.rs",
    "edt_s2.rs",
    "edt_t5.rs",
    "evaluations.rs",
    "evaluations_v3.rs",
    "evaluations_v4.rs",
    "evaluations_v4b.rs",
    "evaluations_v5.rs",
    "evaluations_v14.rs",
    "evaluations_v6.rs",
    "evaluations_v7.rs",
    "evaluations_v8.rs",
    "evaluations_v10.rs",
    "evaluations_v11.rs",
    "evaluations_v3f.rs",
    "evaluations_v16.rs",
    "evaluations_v15.rs",
    "communication_s28.rs",
    "sante.rs",
    "sante_s1.rs",
    "sante_s2.rs",
    "sante_s2b.rs",
    "sante_s2c.rs",
    "sante_s3.rs",
    "sante_s4.rs",
    "sante_s7.rs",
    "inclusion_in1.rs",
    "inclusion_in2.rs",
    "inclusion_in2b.rs",
    "inclusion_in3b.rs",
    "inclusion_in4a.rs",
    "inclusion_in5a.rs",
    "inclusion_in5b.rs",
    "inclusion_in6.rs",
    "inclusion_in7a.rs",
    "inclusion_in7b.rs",
    "inclusion_in8a.rs",
    "inclusion_in8d.rs",
    "inclusion_in9.rs",
    "inclusion_in11a.rs",
    "inclusion_in11b.rs",
    "eleve_propositions.rs",
    "eleve_fusion.rs",
    "eleve_protection.rs",
    "eleve_synthese.rs",
    "personnels.rs",
    "personnels_missions.rs",
    "personnels_equipes.rs",
    "personnels_delegations.rs",
    "personnels_depart.rs",
    "personnels_repartition.rs",
    "personnels_export.rs",
    "personnels_revue.rs",
    "absences_personnels.rs",
    "absences_personnels_pieces.rs",
    "absences_personnels_impact.rs",
    "absences_personnels_reponse.rs",
    "absences_personnels_suppleance.rs",
    "absences_personnels_rcd.rs",
    "absences_personnels_heures.rs",
    "absences_personnels_rattrapages.rs",
    "absences_personnels_greves.rs",
    "stages.rs",
    "personnels_services.rs",
    "structure.rs",
    "structure_offre.rs",
    "structure_calendrier.rs",
    "structure_periodes.rs",
    "structure_cours.rs",
    "structure_groupes.rs",
    "voyages.rs",
    "agenda.rs",
    "internat.rs",
    "internat_nuit.rs",
    "internat_sorties.rs",
    "internat_vie.rs",
    "internat_securite.rs",
    "accueil.rs",
    "visio.rs",
    "documents_courrier.rs",
    "documents_coffre.rs",
    "internat_rentree.rs",
    "voyages_achats.rs",
    "voyages_v0d.rs",
    "voyages_v1.rs",
    "voyages_argent.rs",
    "assiduite.rs",
    "assiduite_familles.rs",
    "discipline.rs",
    "discipline_d2.rs",
    "discipline_d3.rs",
    "discipline_d4.rs",
    "discipline_d7.rs",
    "discipline_d5.rs",
    "discipline_d8.rs",
    "discipline_d9.rs",
    "examens_ex1.rs",
    "examens_ex2.rs",
    "examens_ex3.rs",
    "examens_ex4.rs",
    "examens_ex5.rs",
    "examens_ex6.rs",
    "examens_ex7.rs",
    "examens_ex8.rs",
    "examens_ex11.rs",
    "examens_ex10.rs",
    "examens_ex9.rs",
    "examens_ex12.rs",
    "orientation_or1.rs",
    "orientation_or2.rs",
    "orientation_or3.rs",
    "orientation_or4.rs",
    "orientation_or5.rs",
    "orientation_or7.rs",
    "orientation_or8.rs",
    "orientation_or9.rs",
    "orientation_or10.rs",
    "discipline_d10.rs",
    "discipline_d13.rs",
    "assiduite_verification.rs",
    "assiduite_tableau.rs",
    "documents_verif.rs",
    "accords_s18.rs",
    "espaces.rs",
    "formulaires_s18.rs",
    "mobile_labo.rs",
    "mobile_domaines.rs",
    "rgpd_droits.rs",
    "rgpd_extrait.rs",
    "acces_traces.rs",
    "rgpd_violations.rs",
    "materiel.rs",
    "messagerie_m3.rs",
    "messagerie_m2_m4.rs",
];

pub fn routes() -> Vec<RouteDecl> {
    SOURCES.iter().flat_map(|s| routes_de(s)).collect()
}

fn routes_de(src: &str) -> Vec<RouteDecl> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = src[i..].find(".route(") {
        let debut = i + p + ".route(".len();
        // Fin de l'appel : parenthèse fermante correspondante (hors chaînes).
        let (mut profondeur, mut j, mut en_chaine) = (1usize, debut, false);
        while j < b.len() && profondeur > 0 {
            match b[j] {
                b'\\' if en_chaine => j += 1,
                b'"' => en_chaine = !en_chaine,
                b'(' if !en_chaine => profondeur += 1,
                b')' if !en_chaine => profondeur -= 1,
                _ => {}
            }
            j += 1;
        }
        i = j;
        let interieur = src[debut..j - 1].trim_start();
        let Some(reste) = interieur.strip_prefix('"') else {
            continue;
        };
        let Some(fin_chemin) = reste.find('"') else {
            continue;
        };
        let chemin = reste[..fin_chemin].to_string();
        let expr = &reste[fin_chemin + 1..];
        let eb = expr.as_bytes();
        for (jeton, nom) in METHODES {
            let mut k = 0;
            while let Some(q) = expr[k..].find(jeton) {
                let pos = k + q;
                let avant_ok = pos == 0 || {
                    let c = eb[pos - 1];
                    !(c.is_ascii_alphanumeric() || c == b'_')
                };
                k = pos + jeton.len();
                if !avant_ok {
                    continue;
                }
                let fin = expr[k..].find(')').map(|f| k + f).unwrap_or(expr.len());
                out.push(RouteDecl {
                    chemin: chemin.clone(),
                    methode: nom,
                    handler: expr[k..fin].trim().to_string(),
                });
            }
        }
    }
    out
}

/// Remplace les paramètres `{id}` / `{*rest}` par des valeurs inoffensives.
pub fn instancier(chemin: &str) -> String {
    let neutre = "00000000-0000-4000-8000-000000000001";
    let mut out = String::new();
    let mut reste = chemin;
    while let Some(d) = reste.find('{') {
        out.push_str(&reste[..d]);
        let f = reste[d..].find('}').map(|x| d + x).unwrap_or(reste.len() - 1);
        let nom = &reste[d + 1..f];
        out.push_str(if nom.starts_with('*') { "x" } else { neutre });
        reste = &reste[f + 1..];
    }
    out.push_str(reste);
    out
}
