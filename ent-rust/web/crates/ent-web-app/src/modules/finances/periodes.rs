//! Périodes comptables (socle 24, lot F9) : clôture mensuelle, réouverture du dernier mois, produits constatés d'avance.
//! Aucune règle métier ici : le serveur dit quel mois peut être clos ou rouvert.

use ent_types::finances::{PeriodeComptableDto, ProduitsAvanceDto};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, Confirmation, EtatVide, Niveau, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;

use super::modele::euros;
use super::{date, refus};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

pub fn nom_du_mois(m: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    format!("{} {}", MOIS[m.month0() as usize], m.year())
}

fn a_voir(p: &PeriodeComptableDto) -> String {
    match (p.brouillons, p.non_exportees) {
        (0, 0) => "Rien".into(),
        (b, 0) => format!("{b} brouillon(s)"),
        (0, n) => format!("{n} pièce(s) à exporter"),
        (b, n) => format!("{b} brouillon(s), {n} pièce(s) à exporter"),
    }
}

#[component]
pub fn OngletPeriodes() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().periodes_comptables().await });
    let recharger = Callback::new(move |_| donnees.refetch());
    let ecriture = Ecriture::nouveau(recharger);
    let a_clore = RwSignal::new(None::<chrono::NaiveDate>);
    let a_rouvrir = RwSignal::new(None::<chrono::NaiveDate>);
    let ouvert_clore = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let clore = Callback::new(move |_| {
        let Some(m) = a_clore.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client().clore_periode(m).await?;
            Ok(format!("{} est clos.", nom_du_mois(m)))
        });
    });
    let rouvrir = Callback::new(move |_| {
        let Some(m) = a_rouvrir.get_untracked() else {
            return;
        };
        let texte = motif.get_untracked();
        ecriture.lancer(async move {
            session::client().rouvrir_periode(m, texte).await?;
            a_rouvrir.set(None);
            motif.set(String::new());
            Ok(format!("{} est rouvert.", nom_du_mois(m)))
        });
    });
    view! {
        <section class="pile" aria-labelledby="fin-periodes">
            <h2 id="fin-periodes">"Périodes comptables"</h2>
            <p>"Un mois clos ne reçoit plus d'écriture : un règlement saisi après coup est daté du jour. Les mois se closent dans l'ordre ; la première clôture ferme aussi les mois d'avant."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des périodes…"/> }.into_any(),
                Some(Err(e)) if refus(&e) => view! { <AccesRefuse message="Accès réservé à la comptabilité."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(d)) => view! {
                    {d.anomalies.into_iter().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a.libelle/> }).collect_view()}
                    <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Mois comptables"</caption>
                        <thead><tr><th scope="col">"Mois"</th><th scope="col">"État"</th><th scope="col">"À voir"</th><th scope="col">"Action"</th></tr></thead>
                        <tbody>{d.periodes.into_iter().map(|p| {
                            let mois = p.mois;
                            let (etat, ton) = if p.close { ("Clos", TonEtat::Ok) } else if p.rouverte { ("Rouvert", TonEtat::Avertissement) } else { ("Ouvert", TonEtat::Neutre) };
                            let detail = p.close_par.clone().zip(p.close_le).map(|(qui, le)| format!("par {qui} le {}", le.format("%d/%m/%Y")))
                                .or_else(|| p.motif_reouverture.clone());
                            let voir = if p.close { String::new() } else { a_voir(&p) };
                            view! {
                                <tr>
                                    <th scope="row">{nom_du_mois(mois)}</th>
                                    <td><Badge libelle=etat ton=ton/>{detail.map(|t| view! { <div class="texte-attenue">{t}</div> })}</td>
                                    <td>{voir}</td>
                                    <td>
                                        {p.cloturable.then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| { a_clore.set(Some(mois)); ouvert_clore.set(true); })>"Clore"</Bouton> })}
                                        {p.reouvrable.then(|| view! { <Bouton variante=Variante::Discret
                                            on_click=Callback::new(move |_| a_rouvrir.set(Some(mois)))>"Rouvrir"</Bouton> })}
                                    </td>
                                </tr>
                            }
                        }).collect_view()}</tbody>
                    </table></div>
                }.into_any(),
            }}
            <Confirmation ouvert=ouvert_clore id="fin-clore" titre="Clore ce mois ?"
                message="Plus aucune écriture ne pourra y être datée, ni dans les mois d'avant. Seule la direction pourra le rouvrir, avec un motif." libelle_confirmer="Clore" on_confirmer=clore/>
            <Show when=move || a_rouvrir.get().is_some()>
                <div class="pile carte">
                    <h3>{move || a_rouvrir.get().map(|m| format!("Rouvrir {}", nom_du_mois(m)))}</h3>
                    <ChampTexte id="fin-motif-reouverture" libelle="Motif (au moins 5 caractères)" valeur=motif requis=true/>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=rouvrir>"Rouvrir"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| a_rouvrir.set(None))>"Annuler"</Bouton>
                </div>
            </Show>
        </section>
        <ProduitsAvance/>
    }
}

#[component]
fn ProduitsAvance() -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let arret = RwSignal::new(None::<chrono::NaiveDate>);
    let etat = LocalResource::new(move || {
        let a = arret.get();
        async move {
            match a {
                Some(a) => Some(session::client().produits_d_avance(a).await),
                None => None,
            }
        }
    });
    view! {
        <section class="pile carte" aria-labelledby="fin-pca">
            <h2 id="fin-pca">"Produits constatés d'avance"</h2>
            <p>"Part des pièces émises qui couvre la période après la date d'arrêté, au jour près (à remettre à l'expert-comptable)."</p>
            <ChampTexte id="fin-pca-date" libelle="Date d'arrêté" genre="date" valeur=saisie requis=true/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| arret.set(date(&saisie.get_untracked())))>"Calculer"</Bouton>
            {move || match etat.get().flatten() {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                Some(Ok(p)) => view! { <TableauAvance p=p/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableauAvance(p: ProduitsAvanceDto) -> impl IntoView {
    let sans = p.annuel_sans_periode_centimes;
    if p.lignes.is_empty() && sans == 0 {
        return view! { <EtatVide titre="Aucun produit d'avance" message="Aucune pièce émise ne couvre la période après cette date."/> }.into_any();
    }
    view! {
        <table class="fin-tableau"><caption class="ui-sr">"Produits constatés d'avance"</caption>
            <thead><tr><th scope="col">"Catégorie"</th><th scope="col">"Montant"</th></tr></thead>
            <tbody>
                {p.lignes.into_iter().map(|l| view! { <tr><th scope="row">{l.categorie}</th><td class="fin-nombre">{euros(l.montant_centimes)}</td></tr> }).collect_view()}
                <tr><th scope="row">"Total"</th><td class="fin-nombre">{euros(p.total_centimes)}</td></tr>
            </tbody>
        </table>
        {(sans != 0).then(|| view! { <Alerte niveau=Niveau::Avertissement titre=format!("{} de facturation annuelle sans dates d'année scolaire : à répartir à la main.", euros(sans))/> })}
    }.into_any()
}
