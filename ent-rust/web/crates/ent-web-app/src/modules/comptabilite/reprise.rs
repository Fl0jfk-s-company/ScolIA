//! Compléments de la reprise à la bascule (socle 48, lot CG18) : immobilisations avec leurs amortissements antérieurs et balance de
//! l'exercice précédent (colonne N-1). L'écran n'ajoute aucune règle : contrôle avec la balance d'ouverture et droits sont ceux du
//! serveur.

use ent_types::comptabilite::{
    BalanceN1Body, LigneBalanceN1Body, LigneImmobilisationRepriseBody,
    ReprendreImmobilisationsBody, RepriseImmobilisationsDto,
};
use ent_web_ui::{Bouton, Case, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

/// Une ligne par bien : `libellé;catégorie;mise en service (jj/mm/aaaa);coût;amortissements;mois restants;facture`.
pub fn composer_biens(
    texte: &str,
    accepter_ecart: bool,
) -> Result<ReprendreImmobilisationsBody, String> {
    let mut lignes = Vec::new();
    for (i, l) in texte.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let n = i + 1;
        let c: Vec<&str> = l.split(';').map(str::trim).collect();
        if c.len() < 4 {
            return Err(format!(
                "Ligne {n} : au moins libellé;catégorie;mise en service;coût."
            ));
        }
        let mise_en_service = chrono::NaiveDate::parse_from_str(c[2], "%d/%m/%Y")
            .map_err(|_| format!("Ligne {n} : date de mise en service en jj/mm/aaaa."))?;
        let montant = |s: &str| {
            if s.is_empty() {
                Ok(0)
            } else {
                centimes_depuis_saisie(s).map_err(|_| format!("Ligne {n} : montant illisible."))
            }
        };
        let duree = match c.get(5).copied().unwrap_or("") {
            "" => None,
            m => Some(
                m.parse()
                    .map_err(|_| format!("Ligne {n} : mois restants illisibles."))?,
            ),
        };
        lignes.push(LigneImmobilisationRepriseBody {
            libelle: c[0].to_string(),
            categorie: c[1].to_lowercase(),
            mise_en_service,
            cout_centimes: montant(c[3])?,
            cumul_centimes: montant(c.get(4).copied().unwrap_or(""))?,
            duree_restante_mois: duree,
            facture_ref: c.get(6).filter(|f| !f.is_empty()).map(|f| (*f).to_string()),
        });
    }
    if lignes.is_empty() {
        return Err("Indiquez au moins un bien.".into());
    }
    Ok(ReprendreImmobilisationsBody {
        accepter_ecart,
        lignes,
    })
}

/// Balance de clôture précédente : `compte;débit;crédit` par ligne.
pub fn composer_balance_n1(texte: &str) -> Result<BalanceN1Body, String> {
    let mut lignes = Vec::new();
    for (i, l) in texte.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let n = i + 1;
        let c: Vec<&str> = l.split(';').map(str::trim).collect();
        if c.len() != 3 || c[0].is_empty() {
            return Err(format!(
                "Ligne {n} : format « compte;débit;crédit » attendu."
            ));
        }
        let montant = |s: &str| {
            if s.is_empty() {
                Ok(0)
            } else {
                centimes_depuis_saisie(s).map_err(|_| format!("Ligne {n} : montant illisible."))
            }
        };
        lignes.push(LigneBalanceN1Body {
            compte_numero: c[0].to_string(),
            debit_centimes: montant(c[1])?,
            credit_centimes: montant(c[2])?,
        });
    }
    if lignes.is_empty() {
        return Err("La balance est vide.".into());
    }
    Ok(BalanceN1Body { lignes })
}

pub fn phrase_reprise(r: &RepriseImmobilisationsDto) -> String {
    let ecarts: Vec<String> = r
        .ecarts
        .iter()
        .map(|e| {
            format!(
                "compte {} : biens {}, balance {}",
                e.compte_numero,
                euros(e.biens_centimes),
                euros(e.balance_centimes)
            )
        })
        .collect();
    match (r.nb_biens, ecarts.is_empty()) {
        (0, false) => format!(
            "Rien n'est enregistré, écart avec la balance d'ouverture ({}). Corrigez, ou cochez « accepter l'écart ».",
            ecarts.join(" ; ")
        ),
        (n, true) => format!("{n} bien(s) repris, conformes à la balance d'ouverture."),
        (n, false) => format!("{n} bien(s) repris avec un écart ({}).", ecarts.join(" ; ")),
    }
}

#[component]
pub fn RepriseComplements(exercice: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let biens = RwSignal::new(String::new());
    let accepter = RwSignal::new(false);
    let balance = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let compte_rendu = RwSignal::new(None::<String>);
    view! {
        {move || (moteur.get().a("comptabilite.parametrer") || moteur.get().a("immobilisations.gerer")).then(|| view! {
            <details>
                <summary>"Reprise à la bascule : immobilisations et exercice précédent"</summary>
                {move || moteur.get().a("immobilisations.gerer").then(|| view! {
                    <ZoneTexte id="cg-reprise-biens" libelle="Biens : libellé;catégorie;mise en service (jj/mm/aaaa);coût;amortissements;mois restants;facture" valeur=biens/>
                    <p class="texte-attenue">"Catégories : logiciel, construction, materiel, informatique, mobilier. Saisissez d'abord la balance d'ouverture."</p>
                    <Case id="cg-reprise-ecart" libelle="Accepter un écart avec la balance d'ouverture" coche=accepter/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match (Uuid::parse_str(&exercice.get_untracked()), composer_biens(&biens.get_untracked(), accepter.get_untracked())) {
                            (Err(_), _) => erreur.set(Some("Choisissez un exercice.".into())),
                            (_, Err(m)) => erreur.set(Some(m)),
                            (Ok(id), Ok(b)) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    let r = session::client().cg_reprendre_immobilisations(id, &b).await?;
                                    compte_rendu.set(Some(phrase_reprise(&r)));
                                    Ok("Contrôle effectué.".to_string())
                                })
                            }
                        }
                    })>"Reprendre les immobilisations"</Bouton>
                    {move || compte_rendu.get().map(|m| view! { <p role="status">{m}</p> })}
                })}
                {move || moteur.get().a("comptabilite.parametrer").then(|| view! {
                    <ZoneTexte id="cg-reprise-n1" libelle="Balance de clôture de l'exercice précédent : compte;débit;crédit" valeur=balance/>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match (Uuid::parse_str(&exercice.get_untracked()), composer_balance_n1(&balance.get_untracked())) {
                            (Err(_), _) => erreur.set(Some("Choisissez un exercice.".into())),
                            (_, Err(m)) => erreur.set(Some(m)),
                            (Ok(id), Ok(b)) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    let n = session::client().cg_saisir_balance_n1(id, &b).await?;
                                    Ok(format!("Colonne N-1 alimentée par {n} compte(s). Recalculez les comptes annuels."))
                                })
                            }
                        }
                    })>"Enregistrer la balance précédente"</Bouton>
                })}
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            </details>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_biens_se_composent_ligne_a_ligne() {
        let b = composer_biens(
            "PC;Informatique;01/09/2025;12 000,00;4 000,00;24\nTerrain;construction;01/01/1990;1000",
            false,
        )
        .unwrap();
        assert_eq!((b.lignes.len(), b.lignes[0].cumul_centimes), (2, 400_000));
        assert_eq!(b.lignes[1].duree_restante_mois, None);
        assert!(composer_biens("PC;informatique;2025-09-01;1", false).is_err());
    }

    #[test]
    fn la_balance_precedente_se_compose() {
        let b = composer_balance_n1("512000;900;\n706100;;900").unwrap();
        assert_eq!(b.lignes[1].credit_centimes, 90_000);
        assert!(composer_balance_n1("512000;900").is_err());
    }
}
