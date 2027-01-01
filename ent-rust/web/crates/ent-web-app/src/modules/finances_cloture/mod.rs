//! Ce qui part vers le cabinet et le conseil d'administration (socle 24, F9) : `/web/comptabilite/cabinet`.

use chrono::NaiveDate;
use ent_web_api::types_finances::ReversementTiersBody;
use ent_web_ui::{AccesRefuse, Bouton, ChampTexte, EnTetePage, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_CABINET: &str = "/web/comptabilite/cabinet";

fn lien_dossier(du: &str, au: &str) -> Option<String> {
    let lire = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    let (du, au) = (lire(du)?, lire(au)?);
    (du <= au).then(|| format!("/web/api/finances/dossier-pieces?du={du}&au={au}"))
}

fn lien_rapport(annee: &str) -> Option<String> {
    let (a, b) = annee.split_once('-')?;
    let (a, b): (i32, i32) = (a.parse().ok()?, b.parse().ok()?);
    (b == a + 1).then(|| format!("/web/api/finances/rapport-annuel?annee={a}-{b}"))
}

#[component]
pub fn PageCabinet() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Pièces, tiers et rapport annuel"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Pièces, tiers et rapport annuel".to_string()
            sous_titre="Ce que vous remettez au cabinet, à l'APEL et au conseil d'administration.".to_string()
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
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let annee = RwSignal::new(String::new());
    view! {
        <section class="pile" aria-labelledby="cab-pieces">
            <h2 id="cab-pieces" class="vs-section-titre">"Dossier de pièces"</h2>
            <p class="texte-attenue">"Les factures et avoirs émis entre deux dates, avec leur liste. 1 000 pièces au plus."</p>
            <ChampTexte id="cab-du" genre="date" libelle="Du" valeur=du/>
            <ChampTexte id="cab-au" genre="date" libelle="Au" valeur=au/>
            {move || lien_dossier(&du.get(), &au.get()).map(|href| view! {
                <p><a class="ui-btn ui-btn--secondaire" href=href download="">"Télécharger le dossier"</a></p>
            })}
        </section>
        <section class="pile" aria-labelledby="cab-rapport">
            <h2 id="cab-rapport" class="vs-section-titre">"Rapport annuel"</h2>
            <ChampTexte id="cab-annee" libelle="Année scolaire (par exemple 2026-2027)" valeur=annee/>
            {move || lien_rapport(&annee.get()).map(|href| view! {
                <p><a class="ui-btn ui-btn--secondaire" href=href download="">"Télécharger le rapport (PDF)"</a></p>
            })}
        </section>
        <Tiers/>
    }
}

#[component]
fn Tiers() -> impl IntoView {
    let etat = LocalResource::new(|| async { session::client().reversements_tiers().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| etat.refetch()));
    let article = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    view! {
        <section class="pile" aria-labelledby="cab-tiers">
            <h2 id="cab-tiers" class="vs-section-titre">"Encaissé pour le compte de tiers"</h2>
            {move || match etat.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                Some(Ok(d)) if d.articles.is_empty() => view! { <p>"Aucun article n'est encaissé pour le compte d'un tiers."</p> }.into_any(),
                Some(Ok(d)) => view! {
                    <ul>{d.articles.iter().map(|a| view! {
                        <li>{format!("{} : {} encaissés, {} reversés, {} à reverser",
                            a.libelle, euros(a.encaisse_centimes), euros(a.reverse_centimes), euros(a.reste_centimes()))}</li>
                    }).collect_view()}</ul>
                    <form class="pile" novalidate=true on:submit=move |ev| {
                        ev.prevent_default();
                        let Ok(article_id) = article.get_untracked().parse() else {
                            return ecriture.erreur.set(Some("Choisissez l'article.".to_string()));
                        };
                        let Ok(montant_centimes) = centimes_depuis_saisie(&montant.get_untracked()) else {
                            return ecriture.erreur.set(Some("Montant illisible.".to_string()));
                        };
                        let Ok(verse_le) = NaiveDate::parse_from_str(&date.get_untracked(), "%Y-%m-%d") else {
                            return ecriture.erreur.set(Some("Date du reversement manquante.".to_string()));
                        };
                        let b = ReversementTiersBody { article_id, montant_centimes, verse_le, reference: reference.get_untracked() };
                        ecriture.lancer(async move {
                            session::client().reverser_tiers(&b).await?;
                            Ok("Reversement noté.".to_string())
                        });
                    }>
                        <label for="cab-article">"Article"</label>
                        <select id="cab-article" on:change=move |ev| article.set(event_target_value(&ev))>
                            <option value="">"Choisir…"</option>
                            {d.articles.iter().map(|a| view! {
                                <option value=a.article_id.to_string()>{a.libelle.clone()}</option>
                            }).collect_view()}
                        </select>
                        <ChampTexte id="cab-montant" libelle="Montant reversé (€)" valeur=montant/>
                        <ChampTexte id="cab-date" genre="date" libelle="Versé le" valeur=date/>
                        <ChampTexte id="cab-ref" libelle="Référence du virement ou du chèque" valeur=reference/>
                        <RetourEcriture ecriture=ecriture/>
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Noter le reversement"</Bouton>
                    </form>
                    <ul>{d.historique.into_iter().map(|h| view! {
                        <li>{format!("{} : {} le {} ({})", h.libelle, euros(h.montant_centimes), h.verse_le.format("%d/%m/%Y"), h.reference)}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liens_de_telechargement() {
        assert_eq!(
            lien_dossier("2026-09-01", "2026-09-30").unwrap(),
            "/web/api/finances/dossier-pieces?du=2026-09-01&au=2026-09-30"
        );
        assert!(lien_dossier("2026-10-01", "2026-09-30").is_none());
        assert!(lien_dossier("", "2026-09-30").is_none());
        assert_eq!(
            lien_rapport("2026-2027").unwrap(),
            "/web/api/finances/rapport-annuel?annee=2026-2027"
        );
        assert!(lien_rapport("2026-2028").is_none());
    }
}
