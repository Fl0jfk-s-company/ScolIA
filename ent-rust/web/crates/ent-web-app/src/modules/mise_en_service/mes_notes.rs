//! `/web/comparer-mes-notes` (MSE-206) : le professeur compare les moyennes d'un de ses cours avec celles de l'autre logiciel. Rien
//! n'est gardé, personne d'autre n'est averti.

use ent_types::doublon::*;
use ent_types::evaluations_v3::EnseignementV3Dto;
use ent_web_ui::{Alerte, Bouton, EnTetePage, EtatVide, Selection, Squelette};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::doublon::octets_choisis;
use super::modele_doublon as modele;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageMesNotes() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().eva3_enseignements().await });
    view! {
        <Title text="Comparer mes notes"/>
        <EnTetePage
            surtitre="Notes".to_string()
            titre="Comparer mes notes".to_string()
            sous_titre="Vérifiez vos moyennes avec un tableau sorti de l'autre logiciel. Vous seul voyez le résultat, et rien n'est gardé.".to_string()
        />
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos cours…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let miens: Vec<_> = l.into_iter().filter(|e| e.droit == "saisie").collect();
                if miens.is_empty() {
                    view! { <EtatVide titre="Aucun cours" message="Aucun cours ne vous est confié cette année."/> }.into_any()
                } else {
                    view! { <Comparer cours=miens/> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn Comparer(cours: Vec<EnseignementV3Dto>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let choisi = RwSignal::new(
        cours
            .first()
            .map(|c| c.cours_id.to_string())
            .unwrap_or_default(),
    );
    let periode = RwSignal::new(String::new());
    let resultat = RwSignal::new(None::<MesNotesComparees>);
    let fichier = NodeRef::<leptos::html::Input>::new();
    let options: Vec<(String, String)> = cours
        .iter()
        .map(|c| {
            (
                c.cours_id.to_string(),
                format!("{} · {}", c.cible_code, c.libelle),
            )
        })
        .collect();
    let periodes = LocalResource::new(move || {
        let c = choisi.get();
        async move {
            match Uuid::parse_str(&c) {
                Ok(c) => session::client().eva3_periodes(c).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    Effect::new(move |_| {
        if let Some(Ok(l)) = periodes.get() {
            let jour = crate::noyau::temps::aujourdhui();
            let p = l
                .iter()
                .find(|p| p.date_debut <= jour && jour <= p.date_fin)
                .or_else(|| l.first());
            periode.set(p.map(|p| p.id.to_string()).unwrap_or_default());
        }
    });
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let erreur = move |m: &str| ecriture.erreur.set(Some(m.to_string()));
        let Some(input) = fichier.get_untracked() else {
            return;
        };
        let (Ok(cours_id), Ok(periode_id)) = (
            Uuid::parse_str(&choisi.get_untracked()),
            Uuid::parse_str(&periode.get_untracked()),
        ) else {
            return erreur("Choisissez le cours et la période.");
        };
        resultat.set(None);
        spawn_local(async move {
            let octets = match octets_choisis(&input).await {
                Ok(Some(o)) => o,
                Ok(None) => return erreur("Choisissez le fichier du tableau."),
                Err(m) => return ecriture.erreur.set(Some(m)),
            };
            let tableau = modele::decoder(&octets);
            if let Err(m) = lire_tableau("moyennes", &tableau) {
                return ecriture.erreur.set(Some(m));
            }
            let b = ComparerMesNotes {
                cours_id,
                periode_id,
                tableau,
            };
            ecriture.lancer(async move {
                let r = session::client().doublon_mes_notes(&b).await?;
                resultat.set(Some(r));
                Ok("Comparaison faite.".to_string())
            });
        });
    };
    view! {
        <form class="mac-formulaire" on:submit=envoyer novalidate>
            <Selection id="mn-cours" libelle="Cours" valeur=choisi options=options/>
            {move || periodes.get().and_then(Result::ok).map(|l| {
                let o: Vec<(String, String)> = l.into_iter().map(|p| (p.id.to_string(), p.libelle)).collect();
                view! { <Selection id="mn-periode" libelle="Période" valeur=periode options=o/> }
            })}
            <p class="ui-champ">
                <label for="mn-fichier">"Tableau de l'autre logiciel (CSV)"</label>
                <input id="mn-fichier" type="file" accept=".csv,text/csv,text/plain" node_ref=fichier aria-describedby="mn-aide"/>
                <span id="mn-aide" class="texte-attenue">"Deux colonnes : l'élève (INE, ou nom et prénom) et sa moyenne dans votre matière."</span>
            </p>
            <RetourEcriture ecriture=ecriture/>
            <p><Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Comparer"</Bouton></p>
        </form>
        {move || resultat.get().map(|r| view! { <Resultat r=r/> })}
    }
}

#[component]
fn Resultat(r: MesNotesComparees) -> impl IntoView {
    let (titre, niveau) = modele::phrase_mes_notes(&r);
    let vide = r.ecarts.is_empty();
    let valeur = |v: Option<String>| v.unwrap_or_else(|| "rien".into());
    view! {
        <Alerte niveau=niveau titre=titre/>
        {(!vide).then(|| view! {
            <div class="ui-tableau-defile">
                <table class="ui-tableau">
                    <caption class="ui-sr">"Moyennes qui diffèrent"</caption>
                    <thead><tr>
                        <th scope="col">"Élève"</th><th scope="col">"ScolIA"</th><th scope="col">"Autre logiciel"</th><th scope="col">"Ce qui diffère"</th>
                    </tr></thead>
                    <tbody>
                        {r.ecarts.into_iter().map(|e| view! {
                            <tr>
                                <th scope="row">{e.eleve}</th><td>{valeur(e.valeur_scolia)}</td><td>{valeur(e.valeur_officiel)}</td>
                                <td>{libelle_ecart(&e.nature)}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            </div>
        })}
    }
}
