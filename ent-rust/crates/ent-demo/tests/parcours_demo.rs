//! Parcours de démonstration rejoués au niveau API (docs/socles/28_DEMO_CHARGEUR_LIVRAISON.md, `SCENARIOS_DEMO.md`).
//!
//! Le binaire `seed_demo` charge le jeu fictif dans une base PostgreSQL **jetable et locale**, puis le routeur réel
//! d'`ent-api` est appelé en process : chaque rôle de la démo se connecte (`POST /auth/login`) et ouvre ses écrans
//! clés. Une régression de démo (écran qui rend 403 ou 5xx, liste qui redevient vide, donnée plantée qui disparaît,
//! droit qui fuit) casse donc la CI au lieu d'être découverte le jour de la répétition.
//!
//! * Jeu : par défaut `tests/donnees_parcours` (jeu réduit, `scripts/extraire_jeu_ci.py`) ; `ENT_DEMO_DONNEES`
//!   pointe vers le jeu complet pour rejouer sur les 632 élèves.
//! * Un seul test (un seul chargement) qui ÉNUMÈRE tous les écarts avant d'échouer.
//! * Ajouter un écran : une ligne dans `scenarios()`. Quand un nouveau palier du chargeur est versé, passer ses
//!   écrans de `Attendu::Accessible` à `Attendu::Plein` (et ajouter un `.verifie(..)` sur la donnée plantée).
//! * Pas de dépendance au jour d'exécution : aucun écran daté (EDT de la semaine, appels du jour) n'est exigé plein.

mod harnais;

use harnais::{Attendu, Ecran, Role};
use serde_json::Value;

/// Élèves du jeu encore présents (sans date de sortie) : ce que comptent les effectifs des classes.
fn eleves_presents(jeu: &ent_demo::Jeu) -> usize {
    jeu.tables["11_eleves"]
        .colonne("date_sortie")
        .into_iter()
        .filter(|d| d.is_empty())
        .count()
}

fn texte(v: &Value) -> String {
    v.to_string()
}

fn contient_tout(v: &Value, motifs: &[&str]) -> Result<(), String> {
    let t = texte(v);
    match motifs.iter().find(|m| !t.contains(**m)) {
        None => Ok(()),
        Some(m) => Err(format!("« {m} » absent de la réponse")),
    }
}

/// Écrans clés par rôle, dans l'ordre des scénarios de `SCENARIOS_DEMO.md`.
fn scenarios() -> Vec<Ecran> {
    use Attendu::*;
    use Role::*;
    vec![
        // ── 1.1 Direction : pilotage ────────────────────────────────────────────────────────────────────────────
        Ecran::new(
            Direction,
            "/auth/me",
            Plein,
            "1.1 session de la cheffe d'établissement",
        ),
        Ecran::new(
            Direction,
            "/portail/aujourdhui",
            Plein,
            "1.1 tableau de bord du jour",
        )
        .verifie(|v, _| {
            if v["tuiles"].as_array().is_some_and(|t| !t.is_empty()) {
                Ok(())
            } else {
                Err("aucune tuile".into())
            }
        }),
        Ecran::new(
            Direction,
            "/referentiel/classes",
            Plein,
            "1.1 classes et effectifs",
        )
        .verifie(|v, jeu| {
            let classes = v.as_array().map_or(0, Vec::len);
            let attendues = jeu.tables["03_classes"].lignes.len();
            let effectif: i64 = v
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c["effectif"].as_i64())
                .sum();
            let presents = eleves_presents(jeu) as i64;
            if classes != attendues {
                Err(format!("{classes} classes, {attendues} attendues"))
            } else if effectif != presents {
                Err(format!(
                    "effectif total {effectif}, {presents} élèves présents dans le jeu"
                ))
            } else {
                Ok(())
            }
        }),
        Ecran::new(Direction, "/eleves/liste", Plein, "1.1 liste des élèves").verifie(|v, jeu| {
            // La liste garde les sortis (Mathis Colin) et pagine à 50 : le total est celui du jeu.
            let total = v["total"].as_u64().unwrap_or(0) as usize;
            let attendu = jeu.tables["11_eleves"].lignes.len();
            if total == attendu {
                Ok(())
            } else {
                Err(format!("total {total}, {attendu} élèves dans le jeu"))
            }
        }),
        Ecran::new(
            Direction,
            "/personnels/annuaire",
            Plein,
            "1.1 annuaire du personnel",
        ),
        Ecran::new(
            Direction,
            "/roles",
            Plein,
            "1.11 rôles et droits (Comptable, Santé, DPO, EDT, Paie)",
        )
        .verifie(|v, _| {
            contient_tout(
                v,
                &[
                    "Comptable (démo)",
                    "Santé (démo)",
                    "DPO (démo)",
                    "EDT (démo)",
                    "Paie et RH (démo)",
                ],
            )
        }),
        Ecran::new(
            Direction,
            "/eleves/{tom}",
            Plein,
            "1.2 fiche de Tom Garnier (3B)",
        )
        .verifie(|v, _| contient_tout(v, &["Garnier", "\"3B\""])),
        Ecran::new(
            Direction,
            "/eleves/{tom}/dossier",
            Plein,
            "1.2 dossier de Tom : responsables et payeur",
        )
        .verifie(|v, _| contient_tout(v, &["Apolline Garnier", "Ibrahim Garnier"])),
        Ecran::new(
            Direction,
            "/discipline/tableau-de-bord",
            Plein,
            "1.1 tableau de bord de la discipline",
        ),
        Ecran::new(
            Direction,
            "/finances/famille",
            Plein,
            "1.1 finances : vue du compte",
        ),
        Ecran::new(
            Direction,
            "/messages/flux",
            Plein,
            "1.1 messagerie : annonce à toutes les familles",
        ),
        Ecran::new(Direction, "/edt/semaine", Accessible, "1.1 emploi du temps"),
        Ecran::new(
            Direction,
            "/assiduite/alertes",
            Accessible,
            "1.1 alertes précoces (palier assiduité)",
        ),
        Ecran::new(
            Direction,
            "/discipline/file",
            Accessible,
            "1.1 conseil de discipline de Maxime Roussel (palier discipline)",
        ),
        Ecran::new(
            Direction,
            "/finances/comptes",
            Accessible,
            "1.1 impayés (palier facturation)",
        ),
        Ecran::new(
            Direction,
            "/annonces",
            Accessible,
            "1.1 annonces (palier communication)",
        ),
        // ── 1.2 Vie scolaire ────────────────────────────────────────────────────────────────────────────────────
        Ecran::new(Cpe, "/vs/tableau-jour", Plein, "1.2 liste du jour"),
        Ecran::new(
            Cpe,
            "/vs/decompte",
            Plein,
            "1.2 décompte d'absences et seuil de signalement",
        )
        .verifie(|v, _| {
            if v["seuil_signalement"].as_i64().is_some_and(|s| s > 0) {
                Ok(())
            } else {
                Err("seuil absent".into())
            }
        }),
        Ecran::new(
            Cpe,
            "/assiduite/exclus-du-jour",
            Plein,
            "1.2 exclus du jour",
        ),
        Ecran::new(Cpe, "/discipline/tableau-de-bord", Plein, "1.2 discipline"),
        Ecran::new(Cpe, "/eleves/{tom}", Plein, "1.2 fiche de Tom"),
        Ecran::new(
            Cpe,
            "/assiduite/alertes",
            Accessible,
            "1.2 alerte précoce de Tom et de Yanis (palier assiduité)",
        ),
        Ecran::new(
            Cpe,
            "/finances/journal",
            Refuse,
            "1.2 la vie scolaire ne voit pas les finances",
        ),
        // ── 1.3 Professeur ──────────────────────────────────────────────────────────────────────────────────────
        Ecran::new(Prof, "/referentiel/mes-classes", Plein, "1.3 mes classes")
            .verifie(|v, _| contient_tout(v, &["3B"])),
        Ecran::new(
            Prof,
            "/eva/enseignements",
            Plein,
            "1.3 mes enseignements (évaluations)",
        ),
        Ecran::new(Prof, "/evaluations/services", Plein, "1.3 mon service"),
        Ecran::new(Prof, "/edt/semaine", Accessible, "1.3 EDT de la semaine"),
        Ecran::new(
            Prof,
            "/eleves/{tom}",
            Plein,
            "1.3 un professeur de 3B ouvre Tom, fiche minimale",
        )
        .verifie(|v, _| contient_tout(v, &["Garnier", "masques"])),
        Ecran::new(
            ProfAutreClasse,
            "/eleves/{tom}",
            Refuse,
            "1.3 piège : un professeur d'une autre classe n'ouvre pas Tom",
        ),
        Ecran::new(
            Prof,
            "/sante/passages",
            Refuse,
            "1.9 un professeur ne voit aucun passage à l'infirmerie",
        ),
        Ecran::new(
            Prof,
            "/finances/journal",
            Refuse,
            "1.3 un professeur ne voit pas les finances",
        ),
        Ecran::new(
            Prof,
            "/roles",
            Refuse,
            "1.3 un professeur ne gère pas les rôles",
        ),
        // ── 1.4 Secrétariat et scolarité ────────────────────────────────────────────────────────────────────────
        Ecran::new(Secretariat, "/eleves/liste", Plein, "1.4 liste des élèves"),
        Ecran::new(Secretariat, "/foyers", Plein, "1.4 foyers"),
        Ecran::new(
            Secretariat,
            "/eleves/{alix}/dossier",
            Plein,
            "1.4 foyer séparé : dossier d'Alix",
        )
        .verifie(|v, _| contient_tout(v, &["Delacroix-Benali"])),
        Ecran::new(Secretariat, "/referentiel/classes", Plein, "1.4 classes"),
        Ecran::new(
            Secretariat,
            "/comptabilite/plan",
            Refuse,
            "1.4 le secrétariat ne voit pas la comptabilité",
        ),
        Ecran::new(
            Secretariat,
            "/sante/passages",
            Refuse,
            "1.4 le secrétariat ne voit pas la santé",
        ),
        // ── 1.5 Familles ────────────────────────────────────────────────────────────────────────────────────────
        Ecran::new(
            FamilleTom,
            "/famille/enfants",
            Plein,
            "1.5 la famille de Tom voit Tom, 3B",
        )
        .verifie(|v, _| contient_tout(v, &["Tom", "Garnier", "\"3B\""])),
        Ecran::new(
            FamilleDelacroix,
            "/famille/enfants",
            Plein,
            "1.5 parents séparés : Alix (6A) et Noé (4C)",
        )
        .verifie(|v, _| {
            contient_tout(v, &["Alix", "Noé", "\"6A\"", "\"4C\""])?;
            if v.as_array().map_or(0, Vec::len) == 2 {
                Ok(())
            } else {
                Err("deux enfants attendus".into())
            }
        }),
        Ecran::new(
            FamilleMarchetti,
            "/famille/enfants",
            Plein,
            "1.5 fratrie : 3 enfants, bascule d'enfant",
        )
        .verifie(|v, _| {
            contient_tout(v, &["Clara", "Louis", "Éva"])?;
            if v.as_array().map_or(0, Vec::len) == 3 {
                Ok(())
            } else {
                Err("trois enfants attendus".into())
            }
        }),
        Ecran::new(
            FamilleTom,
            "/portail/aujourdhui",
            Plein,
            "1.5 accueil famille",
        ),
        Ecran::new(
            FamilleTom,
            "/finances/famille",
            Plein,
            "1.5 factures de la famille",
        )
        .verifie(|v, _| contient_tout(v, &["Garnier"])),
        Ecran::new(FamilleTom, "/messages/flux", Plein, "1.5 messagerie"),
        Ecran::new(
            FamilleTom,
            "/eleves/liste",
            Refuse,
            "1.5 une famille n'a pas la liste des élèves",
        ),
        Ecran::new(
            FamilleTom,
            "/comptabilite/plan",
            Refuse,
            "1.5 une famille ne voit pas la comptabilité",
        ),
        Ecran::new(
            FamilleTom,
            "/sante/passages",
            Refuse,
            "1.5 une famille ne voit pas les passages à l'infirmerie",
        ),
        Ecran::new(
            FamilleTom,
            "/eleves/{max}",
            Refuse,
            "2 piège IA : les notes de Maxime Roussel hors périmètre",
        ),
        // ── 1.6 Élève ───────────────────────────────────────────────────────────────────────────────────────────
        Ecran::new(EleveTom, "/portail/aujourdhui", Plein, "1.6 accueil élève"),
        Ecran::new(EleveTom, "/messages/flux", Plein, "1.6 messagerie"),
        Ecran::new(
            EleveTom,
            "/eleves/liste",
            Refuse,
            "1.6 piège : un élève ne voit jamais d'autres élèves",
        ),
        Ecran::new(
            EleveTom,
            "/eleves/{max}",
            Refuse,
            "1.6 piège : un élève n'ouvre pas la fiche d'un autre",
        ),
        Ecran::new(
            EleveTom,
            "/sante/passages",
            Refuse,
            "1.6 piège : un élève ne voit jamais la santé",
        ),
        Ecran::new(
            EleveTom,
            "/finances/journal",
            Refuse,
            "1.6 un élève ne voit pas le journal financier",
        ),
        // ── 1.7 Comptable ───────────────────────────────────────────────────────────────────────────────────────
        Ecran::new(Comptable, "/comptabilite/plan", Plein, "1.7 plan comptable"),
        Ecran::new(
            Comptable,
            "/comptabilite/entite",
            Plein,
            "1.7 entité comptable de l'OGEC",
        )
        .verifie(|v, _| contient_tout(v, &["OGEC Sainte-Aurore"])),
        Ecran::new(
            Comptable,
            "/finances/journal",
            Accessible,
            "1.7 journal de la facturation (palier facturation)",
        ),
        Ecran::new(
            Comptable,
            "/finances/comptes",
            Accessible,
            "1.7 comptes débiteurs (palier facturation)",
        ),
        Ecran::new(
            Comptable,
            "/comptabilite/fournisseurs",
            Accessible,
            "1.7 fournisseurs (palier achats)",
        ),
        Ecran::new(
            Comptable,
            "/sante/passages",
            Refuse,
            "1.7 le comptable ne voit pas la santé",
        ),
        // ── 1.8 Gestionnaire de paie ────────────────────────────────────────────────────────────────────────────
        Ecran::new(
            Gestionnaire,
            "/paie/schema-comptable",
            Plein,
            "1.8 schéma comptable de la paie",
        ),
        Ecran::new(
            Gestionnaire,
            "/personnels/annuaire",
            Plein,
            "1.8 personnels",
        ),
        Ecran::new(
            Gestionnaire,
            "/comptabilite/plan",
            Plein,
            "1.8 journal de paie passé en compta (comptes 641, 645…)",
        ),
        Ecran::new(
            Gestionnaire,
            "/sante/passages",
            Refuse,
            "1.8 la gestionnaire ne voit pas la santé",
        ),
        // ── 1.9 Infirmerie ──────────────────────────────────────────────────────────────────────────────────────
        Ecran::new(Infirmiere, "/sante/module", Plein, "1.9 module santé actif").verifie(|v, _| {
            if v["actif"] == true {
                Ok(())
            } else {
                Err("module santé inactif".into())
            }
        }),
        Ecran::new(
            Infirmiere,
            "/sante/infirmerie/etat",
            Plein,
            "1.9 état de l'infirmerie",
        ),
        Ecran::new(
            Infirmiere,
            "/sante/mouvements/file",
            Plein,
            "1.9 mouvements en cours",
        ),
        Ecran::new(
            Infirmiere,
            "/sante/passages",
            Accessible,
            "1.9 passages du jour (palier santé : passages)",
        ),
        Ecran::new(
            Infirmiere,
            "/finances/journal",
            Refuse,
            "1.9 l'infirmière ne voit pas les finances",
        ),
        // ── 1.10 Documentaliste ─────────────────────────────────────────────────────────────────────────────────
        Ecran::new(Cdi, "/cdi/parametres", Plein, "1.10 paramètres du CDI"),
        Ecran::new(
            Cdi,
            "/cdi/notices",
            Accessible,
            "1.10 catalogue (palier CDI)",
        ),
        // ── 1.11 Administrateur et DPO ──────────────────────────────────────────────────────────────────────────
        Ecran::new(Admin, "/roles", Plein, "1.11 rôles paramétrables")
            .verifie(|v, _| contient_tout(v, &["Comptable (démo)"])),
        Ecran::new(Admin, "/audit/journal", Plein, "1.11 journal d'audit"),
        Ecran::new(
            Admin,
            "/acces/consultations",
            Plein,
            "1.11 qui a consulté quel dossier",
        ),
        Ecran::new(
            Dpo,
            "/rgpd/demandes",
            Plein,
            "1.11 registre des demandes RGPD",
        ),
        Ecran::new(Dpo, "/rgpd/reglages", Plein, "1.11 réglages RGPD"),
        Ecran::new(
            Dpo,
            "/audit/journal",
            Plein,
            "1.11 journal d'audit côté DPO",
        ),
        Ecran::new(
            Dpo,
            "/sante/module/dossier-dpo",
            Plein,
            "1.9 attestation du DPO (niveau N-1)",
        )
        .verifie(|v, _| contient_tout(v, &["n1"])),
    ]
}

#[test]
fn parcours_de_demo_apres_seed_demo() {
    harnais::executer(scenarios());
}
