//! **Simulateur de tarifs** (socle 24, F3, FAC-121 à 124) : `/web/comptabilite/simulateur`. Familles types,
//! scénarios à partir d'une version de grille, calcul et comparaison. Des nombres seulement, aucun nom ;
//! droits et calculs au serveur.

pub mod modele;

use ent_types::finances_grilles::{
    ComparaisonSimulationsDto, ResultatSimulationDto, SimulationResumeDto,
};
use ent_web_api::finances_grilles::NouvelleSimulation;
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::finances_grilles::modele::{annee_valide, euros};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{lire_effectifs, lire_hausse};

const REGIMES: [(&str, &str); 3] = [
    ("externe", "Externe"),
    ("demi_pension", "Demi-pensionnaire"),
    ("interne", "Interne"),
];

fn paires(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
        .collect()
}

#[component]
pub fn PageSimulateur() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Simulateur de tarifs"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Simulateur de tarifs".to_string()
            sous_titre="Ce que rapporterait une grille, et ce qu'elle coûterait à des familles types.".to_string()
        />
        {move || if moteur.get().peut_lire_facturation() {
            view! { <FamillesTypes/> <Scenarios/> }.into_any()
        } else {
            view! { <AccesRefuse message="Le simulateur est réservé à la comptabilité et à la direction."/> }.into_any()
        }}
    }
}

#[component]
fn FamillesTypes() -> impl IntoView {
    let familles = LocalResource::new(|| async { session::client().familles_types().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| familles.refetch()));
    let choix = LocalResource::new(|| async { session::client().fauto_choix_tarifs().await });
    let libelle = RwSignal::new(String::new());
    let tranche = RwSignal::new(String::new());
    let enfants: StoredValue<Vec<(RwSignal<String>, RwSignal<String>)>> = StoredValue::new(
        (0..4)
            .map(|_| {
                (
                    RwSignal::new(String::new()),
                    RwSignal::new("externe".to_string()),
                )
            })
            .collect(),
    );
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let l = libelle.get_untracked().trim().to_string();
        let liste: Vec<(String, String)> = enfants
            .get_value()
            .iter()
            .filter(|(n, _)| !n.get_untracked().is_empty())
            .map(|(n, r)| (n.get_untracked(), r.get_untracked()))
            .collect();
        if l.is_empty() || liste.is_empty() {
            ecriture.erreur.set(Some(
                "Donnez un nom à la famille et le niveau d'au moins un enfant.".into(),
            ));
            return;
        }
        let t = tranche.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            session::client()
                .creer_famille_type(&l, (!t.is_empty()).then_some(t.as_str()), &liste)
                .await?;
            Ok("Famille type ajoutée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="sim-familles">
            <h2 id="sim-familles">"Familles types"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match familles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| familles.refetch())/> }.into_any(),
                Some(Ok(l)) if l.iter().all(|f| !f.actif) => view! {
                    <EtatVide titre="Aucune famille type" message="Ajoutez-en une ci-dessous : elle sert à montrer l'effet d'une grille."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().filter(|f| f.actif).map(|f| {
                            let id = f.id;
                            let detail = f.enfants.iter().map(|e| format!("{} ({})", e.niveau, e.regime)).collect::<Vec<_>>().join(", ");
                            view! {
                                <li class="ui-liste__ligne">
                                    <span><strong>{f.libelle.clone()}</strong>" : "{detail}</span>
                                    <Bouton variante=Variante::Discret libelle_accessible=format!("Retirer {}", f.libelle)
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().desactiver_famille_type(id).await?;
                                            Ok("Famille type retirée.".to_string())
                                        }))>"Retirer"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <form class="ui-formulaire" on:submit=creer novalidate=true>
                <ChampTexte id="sim-fam-nom" libelle="Nom de la famille type" valeur=libelle/>
                <ChampTexte id="sim-fam-tranche" libelle="Code de tranche de quotient (facultatif)" valeur=tranche/>
                {move || choix.get().and_then(Result::ok).map(|c| {
                    let niveaux: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
                        .chain(c.niveaux.iter().map(|n| (n.clone(), n.clone())))
                        .collect();
                    enfants.get_value().into_iter().enumerate().map(|(i, (n, r))| view! {
                        <fieldset>
                            <legend>{format!("Enfant {}", i + 1)}</legend>
                            <Selection id=format!("sim-niv-{i}") libelle="Niveau" valeur=n options=niveaux.clone()/>
                            <Selection id=format!("sim-reg-{i}") libelle="Régime" valeur=r options=paires(&REGIMES)/>
                        </fieldset>
                    }).collect_view()
                })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter la famille type"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Scenarios() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().simulations().await });
    let grilles = LocalResource::new(|| async { session::client().grilles(None).await });
    let resultat = RwSignal::new(None::<ResultatSimulationDto>);
    let comparaison = RwSignal::new(None::<ComparaisonSimulationsDto>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let annee = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let base = RwSignal::new(String::new());
    let mode = RwSignal::new("pourcentage".to_string());
    let hausse = RwSignal::new(String::new());
    let arrondi = RwSignal::new("euro".to_string());
    let effectifs = RwSignal::new(String::new());
    let premier = RwSignal::new(String::new());
    let second = RwSignal::new(String::new());
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let a = annee.get_untracked().trim().to_string();
        let l = libelle.get_untracked().trim().to_string();
        let Ok(b) = Uuid::parse_str(&base.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Choisissez la grille de départ.".into()));
        };
        if !annee_valide(&a) || l.is_empty() {
            return ecriture
                .erreur
                .set(Some("Indiquez l'année (2027-2028) et un nom.".into()));
        }
        let h = match lire_hausse(
            &mode.get_untracked(),
            &hausse.get_untracked(),
            &arrondi.get_untracked(),
        ) {
            Ok(h) => h,
            Err(m) => return ecriture.erreur.set(Some(m)),
        };
        let e = match lire_effectifs(&effectifs.get_untracked()) {
            Ok(e) => e,
            Err(m) => return ecriture.erreur.set(Some(m)),
        };
        let s = NouvelleSimulation {
            annee: a,
            libelle: l,
            base: b,
            hausse: h,
            effectifs: e,
        };
        ecriture.lancer(async move {
            resultat.set(Some(session::client().creer_simulation(&s).await?));
            Ok("Scénario calculé.".to_string())
        });
    };
    let comparer = move |_| {
        let (Ok(a), Ok(b)) = (
            Uuid::parse_str(&premier.get_untracked()),
            Uuid::parse_str(&second.get_untracked()),
        ) else {
            return ecriture
                .erreur
                .set(Some("Choisissez deux scénarios.".into()));
        };
        ecriture.lancer(async move {
            comparaison.set(Some(session::client().comparer_simulations(a, b).await?));
            Ok("Comparaison faite.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="sim-scenarios">
            <h2 id="sim-scenarios">"Scénarios"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun scénario" message="Calculez-en un ci-dessous."/> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
                        .chain(l.iter().map(|s| (s.id.to_string(), s.libelle.clone())))
                        .collect();
                    view! {
                        <ul class="ui-liste">
                            {l.into_iter().map(|s| view! { <Ligne s=s ecriture=ecriture resultat=resultat/> }).collect_view()}
                        </ul>
                        <Selection id="sim-a" libelle="Comparer" valeur=premier options=options.clone()/>
                        <Selection id="sim-b" libelle="Avec" valeur=second options=options/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(comparer)>"Comparer"</Bouton>
                    }.into_any()
                }
            }}
            {move || comparaison.get().map(|c| view! { <Comparaison c=c/> })}
            {move || resultat.get().map(|r| view! { <Resultat r=r/> })}
            <form class="ui-formulaire" on:submit=creer novalidate=true>
                <h3>"Nouveau scénario"</h3>
                <ChampTexte id="sim-annee" libelle="Année simulée" valeur=annee placeholder="2027-2028"/>
                <ChampTexte id="sim-nom" libelle="Nom du scénario" valeur=libelle/>
                {move || grilles.get().and_then(Result::ok).map(|g| {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
                        .chain(g.iter().map(|v| (v.id.to_string(), crate::modules::finances_grilles::modele::titre_version(v))))
                        .collect();
                    view! { <Selection id="sim-base" libelle="Grille de départ" valeur=base options=options/> }
                })}
                <Selection id="sim-mode" libelle="Hausse en" valeur=mode options=paires(&[("pourcentage", "Pourcentage"), ("montant", "Euros")])/>
                <ChampTexte id="sim-hausse" libelle="Hausse (vide : aucune, négatif : baisse)" valeur=hausse inputmode="decimal"/>
                <Selection id="sim-arrondi" libelle="Arrondi" valeur=arrondi options=paires(&[("aucun", "Aucun"), ("euro", "À l'euro"), ("cinq_euros", "À 5 euros")])/>
                <label for="sim-effectifs">"Effectifs prévus, une ligne « niveau ; régime ; nombre » (vide : effectifs actuels)"</label>
                <textarea id="sim-effectifs" rows="4" prop:value=move || effectifs.get()
                    on:input=move |ev| effectifs.set(event_target_value(&ev))></textarea>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Calculer"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Ligne(
    s: SimulationResumeDto,
    ecriture: Ecriture,
    resultat: RwSignal<Option<ResultatSimulationDto>>,
) -> impl IntoView {
    let id = s.id;
    let produit = s
        .produit_simule_centimes
        .map(euros)
        .unwrap_or_else(|| "à calculer".to_string());
    view! {
        <li class="ui-liste__ligne">
            <span><strong>{s.libelle.clone()}</strong>{format!(" ({}) : {produit}", s.annee_scolaire)}</span>
            <Bouton variante=Variante::Discret libelle_accessible=format!("Recalculer {}", s.libelle)
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    resultat.set(Some(session::client().calculer_simulation(id).await?));
                    Ok("Scénario recalculé.".to_string())
                }))>"Voir"</Bouton>
            <Bouton variante=Variante::Discret libelle_accessible=format!("Supprimer {}", s.libelle)
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().supprimer_simulation(id).await?;
                    resultat.set(None);
                    Ok("Scénario supprimé.".to_string())
                }))>"Supprimer"</Bouton>
        </li>
    }
}

#[component]
fn Resultat(r: ResultatSimulationDto) -> impl IntoView {
    view! {
        <section aria-label="Résultat du scénario">
            <h3>{format!("{} : {}", r.libelle, r.annee_scolaire)}</h3>
            <p>{format!("Produit de départ {}, simulé {}, écart {}.", euros(r.produit_base_centimes), euros(r.produit_simule_centimes), euros(r.ecart_centimes))}</p>
            <table>
                <caption>"Produit par article"</caption>
                <thead><tr><th scope="col">"Article"</th><th scope="col">"Départ"</th><th scope="col">"Simulé"</th></tr></thead>
                <tbody>
                    {r.par_article.into_iter().map(|a| view! {
                        <tr><th scope="row">{a.article_libelle}</th><td>{euros(a.produit_base_centimes)}</td><td>{euros(a.produit_simule_centimes)}</td></tr>
                    }).collect_view()}
                </tbody>
            </table>
            {(!r.familles.is_empty()).then(|| view! {
                <table>
                    <caption>"Effet sur les familles types"</caption>
                    <thead><tr><th scope="col">"Famille"</th><th scope="col">"Aujourd'hui"</th><th scope="col">"Simulé"</th><th scope="col">"Écart"</th></tr></thead>
                    <tbody>
                        {r.familles.into_iter().map(|f| view! {
                            <tr><th scope="row">{f.libelle}</th><td>{euros(f.total_base_centimes)}</td><td>{euros(f.total_simule_centimes)}</td><td>{euros(f.ecart_centimes)}</td></tr>
                        }).collect_view()}
                    </tbody>
                </table>
            })}
        </section>
    }
}

#[component]
fn Comparaison(c: ComparaisonSimulationsDto) -> impl IntoView {
    view! {
        <section aria-label="Comparaison">
            <p>{format!("{} contre {} : écart de produit {}.", c.a.libelle, c.b.libelle, euros(c.ecart_produit_centimes))}</p>
            {(!c.familles.is_empty()).then(|| view! {
                <table>
                    <caption>"Familles types"</caption>
                    <thead><tr><th scope="col">"Famille"</th><th scope="col">"Premier"</th><th scope="col">"Second"</th><th scope="col">"Écart"</th></tr></thead>
                    <tbody>
                        {c.familles.into_iter().map(|f| view! {
                            <tr><th scope="row">{f.libelle}</th><td>{euros(f.total_a_centimes)}</td><td>{euros(f.total_b_centimes)}</td><td>{euros(f.ecart_centimes)}</td></tr>
                        }).collect_view()}
                    </tbody>
                </table>
            })}
        </section>
    }
}
