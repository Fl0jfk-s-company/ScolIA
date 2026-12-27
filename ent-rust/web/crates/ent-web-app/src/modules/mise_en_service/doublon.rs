//! `/web/direction/doublon` (MS7) : l'année où deux logiciels tournent ensemble. On dépose un tableau sorti de l'outil officiel ;
//! ScolIA compare et montre ce qui diffère. Le tableau déposé n'est pas gardé.

use ent_types::doublon::*;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille,
    Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_doublon as modele;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::temps::{aujourdhui, date_heure_paris};
use crate::noyau::{navigation, session};

/// Écarts montrés d'un coup.
const PAGE: usize = 100;

/// Octets du fichier choisi ; `None` si aucun.
#[cfg(target_arch = "wasm32")]
pub(super) async fn octets_choisis(
    input: &web_sys::HtmlInputElement,
) -> Result<Option<Vec<u8>>, String> {
    let Some(f) = input.files().and_then(|l| l.get(0)) else {
        return Ok(None);
    };
    if f.size() > TABLEAU_MAX as f64 {
        return Err("Ce tableau est trop gros (2 Mo au plus).".into());
    }
    let tampon = wasm_bindgen_futures::JsFuture::from(f.array_buffer())
        .await
        .map_err(|_| "Ce fichier n'a pas pu être lu.".to_string())?;
    Ok(Some(web_sys::js_sys::Uint8Array::new(&tampon).to_vec()))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn octets_choisis(
    _input: &web_sys::HtmlInputElement,
) -> Result<Option<Vec<u8>>, String> {
    Ok(None)
}

#[component]
pub fn PageDoublon() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let choisi = RwSignal::new(None::<Uuid>);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().doublon().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        <Title text="Comparer avec l'ancien logiciel"/>
        <EnTetePage
            surtitre="Mise en service".to_string()
            titre="Comparer avec l'ancien logiciel".to_string()
            sous_titre="Déposez un tableau sorti de l'outil officiel : ScolIA montre ce qui diffère. Le tableau n'est pas gardé.".to_string()
        />
        {move || match donnees.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement des comparaisons…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(v)) => view! { <Contenu vue=v choisi=choisi recharger=recharger/> }.into_any(),
        }}
        {move || choisi.get().map(|id| view! { <Ecarts depot=id recharger=recharger/> })}
    }
}

#[component]
fn Contenu(
    vue: DoublonVue,
    choisi: RwSignal<Option<Uuid>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let gerer = move || moteur.get().a_etablissement("mise_en_service.gerer");
    let avise = modele::qui_avise(&vue.regime_absences, vue.scolia_avise);
    let bilan = modele::bilan(&vue.depots);
    let vide = vue.depots.is_empty();
    let periodes = StoredValue::new(vue.periodes);
    view! {
        <Alerte niveau=Niveau::Info titre=avise>
            <p><a href=navigation::MODULES>"Changer dans « Modules »"</a></p>
        </Alerte>
        {move || gerer().then(|| view! { <Depot periodes=periodes.get_value() choisi=choisi recharger=recharger/> })}
        {vide.then(|| view! {
            <EtatVide titre="Aucune comparaison" message="Commencez par les effectifs par classe : c'est le plus rapide à vérifier."/>
        })}
        {(!vide).then(|| view! {
            <section class="mac-section" aria-labelledby="dbl-bilan">
                <h2 id="dbl-bilan">"Où en est-on ?"</h2>
                <ul class="ui-liste">
                    {bilan.into_iter().map(|b| {
                        let phrase = modele::phrase_bilan(&b);
                        view! {
                            <li class="ui-ligne">
                                <span><strong>{b.titre}</strong>" "<Badge libelle=format!("{} % identiques", b.dernier) ton=modele::ton_taux(b.dernier)/></span>
                                <span class="texte-attenue">{phrase}</span>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
            <section class="mac-section" aria-labelledby="dbl-depots">
                <h2 id="dbl-depots">"Comparaisons"</h2>
                <ul class="ui-liste">
                    {vue.depots.into_iter().map(|d| view! { <LigneDepot d=d choisi=choisi/> }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn LigneDepot(d: DepotVue, choisi: RwSignal<Option<Uuid>>) -> impl IntoView {
    let id = d.id;
    let taux = d.taux();
    let titre = titre_domaine(&d.domaine);
    let periode = format!(
        "du {} au {}",
        d.periode_debut.format("%d/%m/%Y"),
        d.periode_fin.format("%d/%m/%Y")
    );
    let accessible = format!("Voir les écarts : {titre}, {periode}");
    let detail = format!(
        "{} sur {} identiques, {} à traiter. Déposé le {} par {}.",
        d.concordants,
        d.elements,
        d.ecarts_ouverts,
        date_heure_paris(d.depose_le),
        d.depose_par
    );
    view! {
        <li class="ui-ligne mes-facture">
            <span class="mes-etape__corps">
                <span>{format!("{titre}, {periode} ")}<Badge libelle=format!("{taux} %") ton=modele::ton_taux(taux)/></span>
                <span class="texte-attenue">{detail}</span>
            </span>
            {(d.concordants < d.elements).then(|| view! {
                <Bouton taille=Taille::Compacte variante=Variante::Secondaire libelle_accessible=accessible
                    on_click=Callback::new(move |_| choisi.set(Some(id)))>"Voir les écarts"</Bouton>
            })}
        </li>
    }
}

#[component]
fn Depot(
    periodes: Vec<PeriodeDoublon>,
    choisi: RwSignal<Option<Uuid>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let domaine = RwSignal::new("effectifs".to_string());
    let jour = aujourdhui();
    let debut = RwSignal::new(jour.to_string());
    let fin = RwSignal::new(jour.to_string());
    let periode = RwSignal::new(
        periodes
            .first()
            .map(|p| p.id.to_string())
            .unwrap_or_default(),
    );
    let fichier = NodeRef::<leptos::html::Input>::new();
    let domaines = DOMAINES_DOUBLON
        .iter()
        .map(|(c, l, _)| ((*c).into(), (*l).into()))
        .collect::<Vec<_>>();
    let choix = periodes
        .iter()
        .map(|p| (p.id.to_string(), p.libelle.clone()))
        .collect::<Vec<_>>();
    let sans_periode = choix.is_empty();
    let choix = StoredValue::new(choix);
    let periodes = StoredValue::new(periodes);
    let colonnes = move || {
        domaine.with(|c| {
            DOMAINES_DOUBLON
                .iter()
                .find(|d| d.0 == c)
                .map_or("", |d| d.2)
        })
    };
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let erreur = move |m: &str| ecriture.erreur.set(Some(m.to_string()));
        let Some(input) = fichier.get_untracked() else {
            return;
        };
        let code = domaine.get_untracked();
        // Les moyennes suivent une période de notes ; les effectifs, un seul jour ; les absences, deux dates.
        let (d, f, p) = if code == "moyennes" {
            let choisie = periodes.with_value(|l| {
                l.iter()
                    .find(|p| p.id.to_string() == periode.get_untracked())
                    .cloned()
            });
            let Some(p) = choisie else {
                return erreur("Choisissez la période de notes.");
            };
            (p.debut, p.fin, Some(p.id))
        } else {
            let Ok(f) = fin.get_untracked().parse() else {
                return erreur("Donnez la date.");
            };
            if code == "effectifs" {
                (f, f, None)
            } else {
                let Ok(d) = debut.get_untracked().parse() else {
                    return erreur("Donnez les deux dates.");
                };
                (d, f, None)
            }
        };
        spawn_local(async move {
            let octets = match octets_choisis(&input).await {
                Ok(Some(o)) => o,
                Ok(None) => {
                    return ecriture
                        .erreur
                        .set(Some("Choisissez le fichier du tableau.".into()))
                }
                Err(m) => return ecriture.erreur.set(Some(m)),
            };
            let tableau = modele::decoder(&octets);
            // Lu ici d'abord : une colonne qui manque se dit tout de suite, sans rien envoyer.
            if let Err(m) = lire_tableau(&code, &tableau) {
                return ecriture.erreur.set(Some(m));
            }
            let b = DeposerDoublon {
                domaine: code,
                periode_debut: d,
                periode_fin: f,
                periode_id: p,
                tableau,
            };
            ecriture.lancer(async move {
                let id = session::client().doublon_deposer(&b).await?;
                choisi.set(Some(id));
                Ok("Comparaison faite.".to_string())
            });
        });
    };
    view! {
        <form class="mac-formulaire" on:submit=envoyer novalidate>
            <Selection id="dbl-domaine" libelle="Que comparer ?" valeur=domaine options=domaines/>
            {move || match domaine.get().as_str() {
                "moyennes" => view! {
                    <Selection id="dbl-periode" libelle="Période de notes" valeur=periode options=choix.get_value()
                        aide="Un niveau à la fois : 400 élèves au plus par tableau."/>
                    {sans_periode.then(|| view! { <p>"Aucune période de notes cette année : créez-les d'abord."</p> })}
                }.into_any(),
                "absences" => view! {
                    <div class="mac-paire">
                        <ChampTexte id="dbl-debut" libelle="Du" valeur=debut genre="date"/>
                        <ChampTexte id="dbl-fin" libelle="Au" valeur=fin genre="date"/>
                    </div>
                }.into_any(),
                _ => view! { <ChampTexte id="dbl-jour" libelle="Effectifs à la date du" valeur=fin genre="date"/> }.into_any(),
            }}
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="dbl-fichier">"Tableau de l'ancien logiciel (CSV)"</label>
                <input id="dbl-fichier" class="ui-champ__controle" type="file" accept=".csv,.txt,text/csv,text/plain" node_ref=fichier
                    aria-describedby="dbl-colonnes"/>
                <p id="dbl-colonnes" class="texte-attenue">{move || format!("Colonnes attendues : {}. L'ordre ne compte pas.", colonnes())}</p>
            </div>
            <RetourEcriture ecriture=ecriture/>
            <p><Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Comparer"</Bouton></p>
        </form>
    }
}

#[component]
fn Ecarts(depot: Uuid, recharger: Callback<()>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let montres = RwSignal::new(PAGE);
    let donnees = LocalResource::new(move || {
        version.track();
        async move { session::client().doublon_ecarts(depot).await }
    });
    // Un écart traité change aussi le compte du dépôt.
    let relire = Callback::new(move |_| {
        version.update(|v| *v += 1);
        recharger.run(());
    });
    let moteur = use_droits_moteur();
    view! {
        <section class="mac-section" aria-labelledby="dbl-ecarts">
            <h2 id="dbl-ecarts">"Écarts"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement des écarts…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=relire/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <Alerte niveau=Niveau::Succes titre="Tout est identique."/> }.into_any(),
                Some(Ok(l)) => {
                    let gerer = moteur.get().a_etablissement("mise_en_service.gerer");
                    let reste = l.len().saturating_sub(montres.get());
                    view! {
                        <ul class="mes-etapes">
                            {l.into_iter().take(montres.get()).map(|e| view! { <LigneEcart e=e gerer=gerer relire=relire/> }).collect_view()}
                        </ul>
                        {(reste > 0).then(|| view! {
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| montres.update(|m| *m += PAGE))>
                                {format!("Montrer la suite ({reste})")}
                            </Bouton>
                        })}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn LigneEcart(e: EcartVue, gerer: bool, relire: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(relire);
    let id = e.id;
    let ouvert = e.etat == "ouvert";
    let (etat, ton) = modele::etat_ecart(&e.etat);
    let texte = RwSignal::new(String::new());
    let champ = format!("dbl-ex-{id}");
    let valeurs = modele::valeurs(&e);
    let quoi = format!(
        "{} : {}",
        libelle_indicateur(&e.indicateur),
        libelle_ecart(&e.nature).to_lowercase()
    );
    let traiter = move |etat: &'static str| {
        let explication = Some(texte.get_untracked().trim().to_string()).filter(|t| !t.is_empty());
        if etat == "explique" && explication.is_none() {
            ecriture
                .erreur
                .set(Some("Dites en une phrase d'où vient l'écart.".into()));
            return;
        }
        let b = TraiterEcart {
            etat: etat.into(),
            explication,
        };
        ecriture.lancer(async move {
            session::client().doublon_traiter(id, &b).await?;
            Ok(match b.etat.as_str() {
                "explique" => "Écart expliqué.",
                "signale" => "Écart signalé à l'équipe ScolIA, sans aucun nom.",
                _ => "Écart rouvert.",
            }
            .to_string())
        });
    };
    let sujet = match e.eleve_id {
        Some(x) => view! { <a href=format!("/web/eleves/{x}")>{e.sujet.clone()}</a> }.into_any(),
        None => view! { <span>{e.sujet.clone()}</span> }.into_any(),
    };
    let resume = format!("Traiter l'écart de {}", e.sujet);
    let accessible = format!("Rouvrir l'écart de {}", e.sujet);
    view! {
        <li class="mes-point">
            <div class="mes-point__tete">
                <span class="mes-point__titre">{sujet}</span>
                <Badge libelle=etat ton=ton/>
            </div>
            <p>{quoi}</p>
            {valeurs.map(|v| view! { <p class="texte-attenue">{v}</p> })}
            {e.explication.map(|x| view! { <p class="mac-retour__texte">{x}</p> })}
            <RetourEcriture ecriture=ecriture/>
            {(gerer && ouvert).then(|| view! {
                <details class="mac-details">
                    <summary aria-label=resume>"Traiter"</summary>
                    <ChampTexte id=champ libelle="D'où vient l'écart ?" valeur=texte
                        aide="Exemple : absence saisie le lendemain dans l'ancien logiciel. Cette phrase reste dans l'établissement."/>
                    <p class="mac-liens">
                        <Bouton taille=Taille::Compacte on_click=Callback::new(move |_| traiter("explique"))>"C'est expliqué"</Bouton>
                        <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| traiter("signale"))>"Signaler à ScolIA"</Bouton>
                    </p>
                </details>
            })}
            {(gerer && !ouvert).then(|| view! {
                <Bouton taille=Taille::Compacte variante=Variante::Discret libelle_accessible=accessible
                    on_click=Callback::new(move |_| traiter("ouvert"))>"Rouvrir"</Bouton>
            })}
        </li>
    }
}
