//! Balance âgée des comptes débiteurs (socle 24, FAC-237) : `/web/comptabilite/balance`.

use ent_web_api::types_finances::{BalanceAgeeDto, BalanceCompteDto};
use ent_web_ui::{AccesRefuse, Bouton, EnTetePage, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

pub const ADRESSE_BALANCE: &str = "/web/comptabilite/balance";

/// Colonnes chiffrées, dans l'ordre de l'écran et de l'export.
const COLONNES: [&str; 8] = [
    "À échoir",
    "0 à 30 j",
    "31 à 90 j",
    "91 à 180 j",
    "Plus de 180 j",
    "Gelé",
    "Total dû",
    "En perte",
];

fn montants(c: &BalanceCompteDto) -> [i64; 8] {
    let [a, b, d, e] = c.retards_centimes;
    [
        c.a_echoir_centimes,
        a,
        b,
        d,
        e,
        c.gele_centimes,
        c.total_centimes(),
        c.perte_centimes,
    ]
}

fn totaux(comptes: &[BalanceCompteDto]) -> [i64; 8] {
    comptes.iter().fold([0; 8], |mut t, c| {
        for (s, m) in t.iter_mut().zip(montants(c)) {
            *s += m;
        }
        t
    })
}

fn suivi(c: &BalanceCompteDto) -> String {
    let mut l = c.situations.clone();
    if c.attendu_organisme_centimes > 0 {
        l.push(format!(
            "{} attendus d'un organisme",
            euros(c.attendu_organisme_centimes)
        ));
    }
    l.join(", ")
}

/// Un nom de compte ne doit ni casser une colonne ni être lu comme une formule par le tableur.
fn cellule(s: &str) -> String {
    let s = s.replace(['"', ';', '\n', '\r'], " ");
    s.trim_start_matches(['=', '+', '-', '@', '\t', ' '])
        .to_string()
}

fn csv(d: &BalanceAgeeDto) -> String {
    let mut s = format!("Compte;{};Suivi\n", COLONNES.join(";"));
    for c in &d.comptes {
        let m: Vec<String> = montants(c)
            .iter()
            .map(|m| format!("{},{:02}", m / 100, m % 100))
            .collect();
        s.push_str(&format!(
            "{};{};{}\n",
            cellule(&c.foyer),
            m.join(";"),
            cellule(&suivi(c))
        ));
    }
    s
}

#[component]
pub fn PageBalance() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Impayés par ancienneté"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Impayés par ancienneté".to_string()
            sous_titre="Ce que doit chaque compte aujourd'hui, les plus gros retards d'abord.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_lire_facturation() => view! { <AccesRefuse message="Cette page est réservée à la lecture de la facturation."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let balance = LocalResource::new(|| async { session::client().balance_agee().await });
    let erreur = RwSignal::new(None::<String>);
    view! {
        {move || match balance.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| balance.refetch())/> }.into_any(),
            Some(Ok(d)) if d.comptes.is_empty() => view! { <p>"Aucun compte ne doit quoi que ce soit."</p> }.into_any(),
            Some(Ok(d)) => {
                let t = totaux(&d.comptes);
                let export = StoredValue::new(d.clone());
                view! {
                    {d.tronquee.then(|| view! { <p role="alert">"Trop de pièces ouvertes : la balance est partielle."</p> })}
                    <div class="table-defile">
                        <table>
                            <caption>"Balance âgée des comptes"</caption>
                            <thead>
                                <tr>
                                    <th scope="col">"Compte"</th>
                                    {COLONNES.iter().map(|c| view! { <th scope="col">{*c}</th> }).collect_view()}
                                    <th scope="col">"Suivi"</th>
                                </tr>
                            </thead>
                            <tbody>
                                {d.comptes.iter().map(|c| view! {
                                    <tr>
                                        <th scope="row">{c.foyer.clone()}</th>
                                        {montants(c).into_iter().map(|m| view! { <td>{euros(m)}</td> }).collect_view()}
                                        <td>{suivi(c)}</td>
                                    </tr>
                                }).collect_view()}
                                <tr>
                                    <th scope="row">"Total"</th>
                                    {t.into_iter().map(|m| view! { <td><strong>{euros(m)}</strong></td> }).collect_view()}
                                    <td></td>
                                </tr>
                            </tbody>
                        </table>
                    </div>
                    <p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            let r = export.with_value(|d| enregistrer_telechargement(
                                &format!("impayes-{}.csv", d.date), "text/csv;charset=utf-8", format!("\u{feff}{}", csv(d)).as_bytes()));
                            erreur.set(r.err());
                        })>"Exporter (tableur)"</Bouton>
                    </p>
                    {move || erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
                }.into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_neutralise_les_formules_et_totalise() {
        let c = BalanceCompteDto {
            foyer_id: Default::default(),
            foyer: "=cmd;x".into(),
            a_echoir_centimes: 100,
            retards_centimes: [5, 0, 0, 250],
            gele_centimes: 0,
            perte_centimes: 70,
            attendu_organisme_centimes: 0,
            situations: vec![],
        };
        assert_eq!(totaux(std::slice::from_ref(&c))[6], 355);
        let d = BalanceAgeeDto {
            date: Default::default(),
            comptes: vec![c],
            tronquee: false,
        };
        let ligne = csv(&d).lines().nth(1).unwrap().to_string();
        assert!(ligne.starts_with("cmd x;1,00;0,05;"), "{ligne}");
    }
}
