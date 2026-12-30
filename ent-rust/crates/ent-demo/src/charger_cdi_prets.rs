//! Prêts du CDI de la démo (fichier 61), au comptoir : une carte émise à l'emprunteur, puis le prêt de l'exemplaire par son
//! code-barres ; un prêt déjà rendu dans le jeu est ouvert puis retourné (historique). À lancer après `charger_cdi`
//! (notices et exemplaires).
//!
//! Écarts assumés : le comptoir date lui-même l'ouverture, le retour et l'échéance (aujourd'hui, durée de la catégorie) ;
//! les dates du fichier ne sont pas reproduites, et les prêts « en retard » du jeu ne le sont donc pas. L'emprunteur est une
//! fiche « personne » (nom, prénom) créée pour le prêt, comme au comptoir : le lien nominatif est délié au retour (R-CDI2).
//! Les ouvrages du fichier 60 sont rapprochés des exemplaires par titre et par rang (le service attribue ses propres codes).
//! Rejouable : un exemplaire déjà passé « en prêt » une fois n'est plus touché.

use std::collections::BTreeMap;

use ent_db::cdi_pret::{EnregistrerRetour, OuvrirPret};
use ent_db::dossier_personnes::PersonneSaisie;
use ent_db::PgEnt;
use uuid::Uuid;

use crate::{ErreurDemo, Jeu};

fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

/// Retourne `(prêts ouverts, refus du service)`.
pub async fn charger_cdi_prets(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, Vec<String>), ErreurDemo> {
    let (Some(prets), Some(ouvrages), Some(eleves), Some(classes)) = (
        jeu.tables.get("61_cdi_prets"),
        jeu.tables.get("60_cdi_ouvrages"),
        jeu.tables.get("11_eleves"),
        jeu.tables.get("03_classes"),
    ) else {
        return Ok((0, Vec::new()));
    };
    ent.cdi_categories_amorcer_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("catégories d'emprunteurs"))?;
    // Catalogue : titre → exemplaires (par code-barres croissant).
    let mut catalogue = Vec::new();
    loop {
        let page = ent
            .cdi_notices_chercher_for_actor(
                etab,
                admin,
                "admin",
                ent_db::cdi::RechercheNotices {
                    q: None,
                    nature: None,
                    avec_retirees: false,
                    limite: Some(100),
                    decalage: Some(catalogue.len() as i64),
                },
            )
            .await
            .map_err(etape("catalogue"))?;
        let n = page.len();
        catalogue.extend(page);
        if n < 100 {
            break;
        }
    }
    let mut exemplaires_de: BTreeMap<String, Vec<(Uuid, String)>> = BTreeMap::new();
    for n in &catalogue {
        let mut ex = ent
            .cdi_exemplaires_lister_for_actor(etab, admin, "admin", n.id)
            .await
            .map_err(etape("exemplaires"))?;
        ex.sort_by(|a, b| a.code_barres.cmp(&b.code_barres));
        exemplaires_de.insert(n.titre.clone(), ex.into_iter().map(|e| (e.id, e.code_barres)).collect());
    }
    // Ouvrage du jeu → (exemplaire, code-barres) : le k-ième ouvrage d'un titre prend le k-ième exemplaire.
    let mut rang: BTreeMap<&str, usize> = BTreeMap::new();
    let mut exemplaire_de: BTreeMap<&str, (Uuid, String)> = BTreeMap::new();
    for (id, titre) in ouvrages.colonne("id").into_iter().zip(ouvrages.colonne("titre")) {
        let k = rang.entry(titre).or_default();
        if let Some(e) = exemplaires_de.get(titre).and_then(|v| v.get(*k)) {
            exemplaire_de.insert(id, e.clone());
        }
        *k += 1;
    }
    let (cyc_code, cyc) = (classes.colonne("code"), classes.colonne("cycle"));
    let eleve = |id: &str| {
        let t = eleves;
        let i = t.colonne("id").iter().position(|x| *x == id)?;
        let g = |c: &str| t.colonne(c)[i].to_string();
        let cycle = cyc_code.iter().position(|c| *c == g("classe")).map(|j| cyc[j]).unwrap_or("college");
        Some((g("nom"), g("prenom"), if cycle == "lycee" { "eleve_lycee" } else { "eleve_college" }))
    };
    // Prêts par exemplaire, du plus ancien au plus récent.
    let mut par_exemplaire: BTreeMap<Uuid, Vec<(String, String, bool, String)>> = BTreeMap::new();
    let (pid, pouv, pel, pdate, pret_eff) = (
        prets.colonne("id"),
        prets.colonne("ouvrage_id"),
        prets.colonne("eleve_id"),
        prets.colonne("pret"),
        prets.colonne("retour_effectif"),
    );
    let _ = pid;
    let mut refus = Vec::new();
    for i in 0..pouv.len() {
        match exemplaire_de.get(pouv[i]) {
            Some((ex, code)) => par_exemplaire.entry(*ex).or_default().push((
                pdate[i].to_string(),
                pel[i].to_string(),
                !pret_eff[i].is_empty(),
                code.clone(),
            )),
            None => refus.push(format!("prêt de l'ouvrage {} : aucun exemplaire correspondant", pouv[i])),
        }
    }
    let mut n = 0;
    for (ex, mut lignes) in par_exemplaire {
        let faits = ent
            .cdi_exemplaire_faits_for_actor(etab, admin, "admin", ex)
            .await
            .map_err(etape("faits de l'exemplaire"))?;
        if faits.iter().any(|f| f.apres.as_deref() == Some("en_pret")) {
            continue;
        }
        lignes.sort();
        // Les prêts rendus d'abord, le prêt en cours en dernier.
        lignes.sort_by_key(|l| !l.2);
        for (_, el, rendu, code) in lignes {
            let Some((nom, prenom, categorie)) = eleve(&el) else {
                refus.push(format!("prêt de {code} : élève {el} inconnu du jeu"));
                continue;
            };
            let personne = ent
                .creer_personne_for_actor(
                    etab,
                    admin,
                    "admin",
                    &PersonneSaisie {
                        nom,
                        prenom: Some(prenom),
                        civilite: None,
                        email: None,
                        telephone: None,
                        telephone_2: None,
                        adresse: None,
                    },
                )
                .await
                .map_err(etape("fiche emprunteur"))?;
            let carte = ent
                .cdi_carte_emettre_for_actor(etab, admin, "admin", personne.id, categorie)
                .await
                .map_err(etape("carte"))?;
            let ouvert = ent
                .cdi_pret_ouvrir_for_actor(
                    etab,
                    admin,
                    "admin",
                    OuvrirPret { jeton: carte.jeton, personne_id: None, code_barres: code.clone(), derogation_motif: None },
                )
                .await;
            match ouvert {
                Ok(_) => {
                    n += 1;
                    if rendu {
                        if let Err(e) = ent
                            .cdi_pret_retour_for_actor(
                                etab,
                                admin,
                                "admin",
                                EnregistrerRetour { code_barres: code.clone(), etat: None },
                            )
                            .await
                        {
                            refus.push(format!("retour de {code} : {e}"));
                        }
                    }
                }
                Err(e) => refus.push(format!("prêt de {code} : {e}")),
            }
        }
    }
    Ok((n, refus))
}
