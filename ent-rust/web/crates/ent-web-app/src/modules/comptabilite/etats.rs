//! États de contrôle (socle 48, lot CG9) : grand livre d'un compte, récapitulatif des journaux, balance à une date, balance âgée des
//! tiers. Lecture seule sur les écritures validées ; les tiers s'affichent par leur numéro (R-CG21). Les droits sont ceux du serveur.

use chrono::NaiveDate;
use ent_types::comptabilite::{
    BalanceAgeeDto, BalanceAgeeLigneDto, BalanceDetailleeDto, GrandLivreDto, JournalRecapDto,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::euros;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Date saisie (`AAAA-MM-JJ`) ; vide : aucune.
pub fn date_facultative(s: &str) -> Result<Option<NaiveDate>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "Date invalide (AAAA-MM-JJ).".to_string())
}

pub fn lignes_grand_livre(g: &GrandLivreDto) -> Vec<String> {
    let mut v = vec![format!(
        "{} {} — report {}, débit {}, crédit {}, solde {}",
        g.compte_numero,
        g.compte_libelle,
        euros(g.report_centimes),
        euros(g.total_debit_centimes),
        euros(g.total_credit_centimes),
        euros(g.solde_centimes)
    )];
    for l in &g.lignes {
        v.push(format!(
            "{} · {} n°{} · {}{}{} · débit {}, crédit {}, solde {}",
            l.date_ecriture.format("%d/%m/%Y"),
            l.journal_code,
            l.numero
                .map(|n| n.to_string())
                .unwrap_or_else(|| "—".into()),
            l.libelle,
            l.piece_ref
                .as_deref()
                .map(|p| format!(" ({p})"))
                .unwrap_or_default(),
            l.tiers_numero
                .as_deref()
                .map(|t| format!(" [{t}]"))
                .unwrap_or_default(),
            euros(l.debit_centimes),
            euros(l.credit_centimes),
            euros(l.solde_centimes)
        ));
    }
    v
}

pub fn lignes_journaux(j: &[JournalRecapDto]) -> Vec<String> {
    j.iter()
        .map(|j| {
            let plage = match (j.premier_numero, j.dernier_numero) {
                (Some(p), Some(d)) => format!("n°{p} à {d}"),
                _ => "sans numéro".to_string(),
            };
            format!(
                "{} {} : {} écriture(s), {}, débit {}, crédit {}",
                j.journal_code,
                j.journal_libelle,
                j.nb_ecritures,
                plage,
                euros(j.debit_centimes),
                euros(j.credit_centimes)
            )
        })
        .collect()
}

pub fn lignes_balance(b: &BalanceDetailleeDto) -> Vec<String> {
    let mut v: Vec<String> = b
        .lignes
        .iter()
        .map(|l| {
            format!(
                "{} {} : débit {}, crédit {}, solde {}",
                l.compte_numero,
                l.compte_libelle,
                euros(l.debit_centimes),
                euros(l.credit_centimes),
                if l.solde_debiteur_centimes > 0 {
                    format!("débiteur {}", euros(l.solde_debiteur_centimes))
                } else if l.solde_crediteur_centimes > 0 {
                    format!("créditeur {}", euros(l.solde_crediteur_centimes))
                } else {
                    "nul".to_string()
                }
            )
        })
        .collect();
    v.push(format!(
        "Total : débit {}, crédit {}{}",
        euros(b.total_debit_centimes),
        euros(b.total_credit_centimes),
        if b.total_debit_centimes == b.total_credit_centimes {
            " (équilibrée)"
        } else {
            " (DÉSÉQUILIBRÉE)"
        }
    ));
    v
}

fn ligne_agee(l: &BalanceAgeeLigneDto) -> String {
    format!(
        "{} ({}) : non échu {}, jusqu'à 30 j {}, 31 à 60 j {}, 61 à 90 j {}, plus de 90 j {}{} — total {}",
        l.tiers_numero,
        l.type_tiers,
        euros(l.non_echu_centimes),
        euros(l.jusqu_a_30_centimes),
        euros(l.de_31_a_60_centimes),
        euros(l.de_61_a_90_centimes),
        euros(l.plus_de_90_centimes),
        if l.avance_centimes > 0 { format!(", en avance {}", euros(l.avance_centimes)) } else { String::new() },
        euros(l.total_centimes)
    )
}

pub fn lignes_balance_agee(b: &BalanceAgeeDto) -> Vec<String> {
    let mut v = vec![format!(
        "Créances au {} : {}",
        b.au.format("%d/%m/%Y"),
        euros(b.total_creances_centimes)
    )];
    v.extend(b.creances.iter().map(ligne_agee));
    v.push(format!("Dettes : {}", euros(b.total_dettes_centimes)));
    v.extend(b.dettes.iter().map(ligne_agee));
    v
}

#[derive(Clone, PartialEq)]
enum Demande {
    GrandLivre(String, Option<NaiveDate>, Option<NaiveDate>),
    Journaux(Option<NaiveDate>, Option<NaiveDate>),
    Balance(Option<NaiveDate>),
    Agee(NaiveDate),
}

#[component]
pub fn Etats(exercice: RwSignal<String>) -> impl IntoView {
    let genre = RwSignal::new("balance".to_string());
    let compte = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let demande = RwSignal::new(None::<Demande>);
    let resultat = LocalResource::new(move || {
        let (d, ex) = (demande.get(), exercice.get());
        async move {
            let (Some(d), Ok(id)) = (d, Uuid::parse_str(&ex)) else {
                return Ok(Vec::<String>::new());
            };
            let c = session::client();
            match d {
                Demande::GrandLivre(compte, du, au) => c
                    .cg_grand_livre(id, &compte, du, au)
                    .await
                    .map(|g| lignes_grand_livre(&g)),
                Demande::Journaux(du, au) => {
                    c.cg_journaux(id, du, au).await.map(|j| lignes_journaux(&j))
                }
                Demande::Balance(au) => c
                    .cg_balance_detaillee(id, au)
                    .await
                    .map(|b| lignes_balance(&b)),
                Demande::Agee(au) => c
                    .cg_balance_agee(id, au)
                    .await
                    .map(|b| lignes_balance_agee(&b)),
            }
        }
    });
    let options = vec![
        ("balance".to_string(), "Balance à une date".to_string()),
        (
            "grand_livre".to_string(),
            "Grand livre d'un compte".to_string(),
        ),
        (
            "journaux".to_string(),
            "Récapitulatif des journaux".to_string(),
        ),
        ("agee".to_string(), "Balance âgée des tiers".to_string()),
    ];
    view! {
        <section aria-labelledby="cg-etats">
            <h2 id="cg-etats" class="vs-section-titre">"États de contrôle"</h2>
            <p class="texte-attenue">"Lus sur les écritures validées uniquement. Les familles et fournisseurs apparaissent par leur numéro de tiers."</p>
            <Selection id="cg-etat-genre" libelle="État" valeur=genre options=options/>
            {move || (genre.get() == "grand_livre").then(|| view! {
                <ChampTexte id="cg-etat-compte" libelle="Compte (numéro)" valeur=compte/>
            })}
            {move || (genre.get() == "grand_livre" || genre.get() == "journaux").then(|| view! {
                <ChampTexte id="cg-etat-du" libelle="Du (facultatif)" valeur=du genre="date"/>
            })}
            <ChampTexte id="cg-etat-au" libelle="Au (obligatoire pour la balance âgée)" valeur=au genre="date"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton on_click=Callback::new(move |_| {
                let compose = || -> Result<Demande, String> {
                    let (d, a) = (date_facultative(&du.get_untracked())?, date_facultative(&au.get_untracked())?);
                    Ok(match genre.get_untracked().as_str() {
                        "grand_livre" => {
                            let c = compte.get_untracked().trim().to_string();
                            if c.is_empty() {
                                return Err("Numéro de compte obligatoire.".into());
                            }
                            Demande::GrandLivre(c, d, a)
                        }
                        "journaux" => Demande::Journaux(d, a),
                        "agee" => Demande::Agee(a.ok_or_else(|| "Date « Au » obligatoire pour la balance âgée.".to_string())?),
                        _ => Demande::Balance(a),
                    })
                };
                match compose() {
                    Err(m) => erreur.set(Some(m)),
                    Ok(d) => {
                        erreur.set(None);
                        demande.set(Some(d));
                    }
                }
            })>"Afficher"</Bouton>
            {move || match resultat.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de l'état…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| resultat.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Choisissez un état et appuyez sur « Afficher »."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|t| view! { <li class="voy-ligne">{t}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::comptabilite::BalanceDetailLigneDto;

    #[test]
    fn dates_facultatives() {
        assert_eq!(date_facultative(""), Ok(None));
        assert_eq!(
            date_facultative(" 2026-12-09 "),
            Ok(NaiveDate::from_ymd_opt(2026, 12, 9))
        );
        assert!(date_facultative("09/12/2026").is_err());
    }

    #[test]
    fn la_balance_dit_si_elle_est_equilibree() {
        let l = BalanceDetailLigneDto {
            compte_numero: "411000".into(),
            compte_libelle: "Clients".into(),
            debit_centimes: 9_000,
            credit_centimes: 0,
            solde_debiteur_centimes: 9_000,
            solde_crediteur_centimes: 0,
        };
        let mut b = BalanceDetailleeDto {
            au: None,
            lignes: vec![l],
            total_debit_centimes: 9_000,
            total_credit_centimes: 9_000,
        };
        let t = lignes_balance(&b);
        assert!(
            t[0].contains("débiteur") && t[1].contains("équilibrée"),
            "{t:?}"
        );
        b.total_credit_centimes = 8_000;
        assert!(lignes_balance(&b)[1].contains("DÉSÉQUILIBRÉE"));
    }

    #[test]
    fn les_journaux_montrent_la_plage_de_numeros() {
        let j = JournalRecapDto {
            journal_code: "VT".into(),
            journal_libelle: "Ventes".into(),
            nb_ecritures: 2,
            premier_numero: Some(1),
            dernier_numero: Some(2),
            debit_centimes: 100,
            credit_centimes: 100,
        };
        assert!(lignes_journaux(&[j])[0].contains("n°1 à 2"));
    }
}
