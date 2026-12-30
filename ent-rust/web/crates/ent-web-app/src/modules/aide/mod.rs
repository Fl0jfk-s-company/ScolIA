//! `/web/aide` (socle 28, MS10) : prise en main, recherche dans l'aide, nouveautés ; et le bouton « ? » posé sur chaque écran.
//! L'aide est livrée avec l'application : elle ne lit aucune donnée de l'établissement (R-MSE19).

pub mod modele;

use ent_types::aide::{code_nouveaute, AideVue, FicheVue, NouveauteVue, TauxAide};
use ent_types::portail_perso::ecran_sans_identifiant;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, LienBouton, Squelette, Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::{navigation, session};

const ID_BOUTON: &str = "aide-ecran-bouton";
const ID_PANNEAU: &str = "aide-ecran";
const ID_TITRE: &str = "aide-ecran-titre";

/// Bouton « ? » de la coquille : ce qu'il faut savoir de la page ouverte. Rien n'est demandé au serveur avant le premier clic.
#[component]
pub fn AideEcran(#[prop(into)] chemin: Signal<String>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    // Changer de page referme : l'aide affichée ne serait plus la bonne.
    Effect::new(move |_| {
        chemin.track();
        ouvert.set(false);
    });
    let fermer = move || {
        ouvert.set(false);
        focaliser(ID_BOUTON);
    };
    let basculer = move |_| {
        if ouvert.get_untracked() {
            fermer();
        } else {
            ouvert.set(true);
            focaliser(ID_TITRE);
        }
    };
    let au_clavier = move |ev: leptos::ev::KeyboardEvent| {
        if ev.key() == "Escape" {
            fermer();
        }
    };
    view! {
        <div class="aide-zone">
            <button type="button" id=ID_BOUTON class="aide-bouton" aria-label="Aide sur cette page" title="Aide sur cette page"
                aria-expanded=move || ouvert.get().to_string() aria-controls=ID_PANNEAU on:click=basculer>
                <span aria-hidden="true">"?"</span>
            </button>
            <aside id=ID_PANNEAU class="aide-panneau" aria-labelledby=ID_TITRE hidden=move || !ouvert.get() on:keydown=au_clavier>
                <div class="aide-panneau__tete">
                    <h2 id=ID_TITRE tabindex="-1">"Aide sur cette page"</h2>
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire libelle_accessible="Fermer l'aide"
                        on_click=Callback::new(move |_| fermer())>"Fermer"</Bouton>
                </div>
                {move || ouvert.get().then(|| view! { <CorpsAide chemin=chemin.get()/> })}
            </aside>
        </div>
    }
}

#[component]
fn CorpsAide(chemin: String) -> impl IntoView {
    let c = StoredValue::new(chemin.clone());
    let fiches =
        LocalResource::new(
            move || async move { session::client().aide_ecran(&c.get_value()).await },
        );
    let recharger = Callback::new(move |_| fiches.refetch());
    let signaler = format!(
        "{}?ecran={}",
        navigation::SIGNALER,
        ecran_sans_identifiant(&chemin)
    );
    view! {
        {move || match fiches.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'aide…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <p>"Pas de fiche pour cette page. Cherchez dans toute l'aide, avec vos mots."</p>
            }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|f| {
                let lien = modele::lien_utile(f.lien.as_deref(), &c.get_value());
                view! { <CorpsFiche f=FicheVue { lien, ..f } titre=true/> }
            }).collect_view().into_any(),
        }}
        <p class="mac-liens">
            <a href=navigation::AIDE>"Toute l'aide"</a>
            <a href=navigation::ETAT_SERVICE>"État du service"</a>
            <a href=signaler>"Signaler un problème"</a>
        </p>
    }
}

/// Une fiche dépliée : étapes numérotées, précision, lien vers l'écran.
#[component]
fn CorpsFiche(f: FicheVue, #[prop(optional)] titre: bool) -> impl IntoView {
    view! {
        <div class="aide-fiche">
            {titre.then(|| view! { <h3>{f.titre}</h3> })}
            <ol>{f.etapes.into_iter().map(|e| view! { <li>{e}</li> }).collect_view()}</ol>
            {f.astuce.map(|a| view! { <p class="texte-attenue">{a}</p> })}
            {f.lien.map(|l| view! { <p class="aide-fiche__lien"><a href=l>"Aller à l'écran"</a></p> })}
        </div>
    }
}

/// Une fiche repliée, à marquer « lue » quand elle est dans le parcours.
#[component]
fn Fiche(f: FicheVue, marquable: bool, deplie: bool, ecriture: Ecriture) -> impl IntoView {
    let lue = f.lue;
    let code = StoredValue::new(f.code.clone());
    let titre = f.titre.clone();
    let bouton = if lue { "Remettre à lire" } else { "J'ai lu" };
    let accessible = format!("{bouton} : {titre}");
    let marquer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .aide_marquer(&code.get_value(), !lue)
                .await?;
            Ok(if lue {
                "Fiche à relire."
            } else {
                "Fiche lue."
            }
            .to_string())
        })
    });
    view! {
        <li class="aide-ligne">
            <details class="mac-details" open=deplie>
                <summary>
                    {titre}
                    {(marquable && lue).then(|| view! { " " <Badge libelle="Lue" ton=TonEtat::Ok/> })}
                </summary>
                <CorpsFiche f=f/>
                {marquable.then(|| view! {
                    <p class="aide-sans-impression"><Bouton taille=Taille::Compacte variante=Variante::Secondaire
                        libelle_accessible=accessible on_click=marquer>{bouton}</Bouton></p>
                })}
            </details>
        </li>
    }
}

#[component]
pub fn PageAide() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().aide().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    // La visite garde sa place quand l'aide se recharge après chaque fiche lue.
    let visite = RwSignal::new(None::<usize>);
    let moteur = use_droits_moteur();
    let support = move || moteur.get().a_etablissement("support.demander");
    view! {
        <Title text="Aide"/>
        <EnTetePage
            titre="Aide".to_string()
            sous_titre="Des fiches courtes. Sur chaque écran, le bouton « ? » montre celles qui le concernent.".to_string()
        />
        <Recherche/>
        <p class="mac-liens">
            <LienBouton href=navigation::ETAT_SERVICE variante=Variante::Secondaire>"État du service"</LienBouton>
            <LienBouton href=format!("{}?ecran=aide", navigation::SIGNALER) variante=Variante::Secondaire>"Signaler un problème ou une idée"</LienBouton>
            {move || support().then(|| view! {
                <LienBouton href=navigation::SUPPORT variante=Variante::Secondaire>"Demander à l'équipe ScolIA"</LienBouton>
            })}
        </p>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement de l'aide…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(a)) => view! { <Contenu aide=a recharger=recharger visite=visite/> }.into_any(),
        }}
    }
}

/// Visite guidée de l'ENT pour mon rôle (MSE-238) : les fiches de mon parcours, une à une, avec l'écran à ouvrir.
#[component]
fn VisiteGuidee(
    parcours: StoredValue<Vec<FicheVue>>,
    visite: RwSignal<Option<usize>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let nombre = parcours.with_value(Vec::len);
    let commencer = move |_| visite.set(Some(parcours.with_value(|p| modele::premiere_a_voir(p))));
    view! {
        {move || match visite.get().and_then(|i| parcours.with_value(|p| p.get(i).cloned().map(|f| (i, f)))) {
            None => (nombre > 0).then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(commencer)>"Faire la visite guidée"</Bouton>
            }).into_any(),
            Some((i, f)) => {
                let code = StoredValue::new(f.code.clone());
                let suivante = move || visite.set((i + 1 < nombre).then_some(i + 1));
                view! {
                    <div class="mac-section aide-visite" role="group" aria-label="Visite guidée">
                        <p class="texte-attenue">{format!("Étape {} sur {nombre}", i + 1)}</p>
                        <h3>{f.titre.clone()}</h3>
                        <ol>{f.etapes.iter().map(|e| view! { <li>{e.clone()}</li> }).collect_view()}</ol>
                        {f.astuce.clone().map(|a| view! { <p class="texte-attenue">{a}</p> })}
                        {f.lien.clone().map(|l| view! { <p><a href=l>"Ouvrir cet écran"</a></p> })}
                        <p class="mac-liens">
                            {(i > 0).then(|| view! {
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| visite.set(Some(i - 1)))>"Précédent"</Bouton>
                            })}
                            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
                                suivante();
                                let c = code.get_value();
                                ecriture.lancer(async move {
                                    session::client().aide_marquer(&c, true).await?;
                                    Ok(String::new())
                                });
                            })>{if i + 1 < nombre { "J'ai compris, suivant" } else { "Terminer la visite" }}</Bouton>
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| visite.set(None))>"Quitter"</Bouton>
                        </p>
                    </div>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Recherche() -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let question = RwSignal::new(String::new());
    let trouvees = LocalResource::new(move || {
        let q = question.get();
        async move {
            if q.trim().is_empty() {
                None
            } else {
                Some(session::client().aide_chercher(&q).await)
            }
        }
    });
    let recharger = Callback::new(move |_| trouvees.refetch());
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        question.set(saisie.get_untracked());
    };
    view! {
        <form class="mac-formulaire mac-formulaire--ligne aide-sans-impression" role="search" on:submit=chercher novalidate>
            <ChampTexte id="aide-question" libelle="Votre question" valeur=saisie genre="search"
                placeholder="Comment justifier une absence ?"/>
            <Bouton soumettre=true>"Chercher"</Bouton>
        </form>
        <div aria-live="polite">
            {move || match trouvees.get().flatten() {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p>"Aucune fiche ne répond à cette question. Essayez d'autres mots, ou signalez ce qui bloque."</p>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <h2>"Réponses"</h2>
                    {l.into_iter().map(|f| view! { <CorpsFiche f=f titre=true/> }).collect_view()}
                }.into_any(),
            }}
        </div>
    }
}

#[component]
fn Contenu(
    aide: AideVue,
    recharger: Callback<()>,
    visite: RwSignal<Option<usize>>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let deplie = RwSignal::new(false);
    let phrase = modele::phrase_avancement(&aide.parcours);
    let (parcours, fiches) = (
        StoredValue::new(aide.parcours),
        StoredValue::new(aide.fiches),
    );
    let liste = move |l: Vec<FicheVue>, marquable: bool| {
        let d = deplie.get();
        view! {
            <ul class="aide-liste">
                {l.into_iter().map(|f| view! { <Fiche f=f marquable=marquable deplie=d ecriture=ecriture/> }).collect_view()}
            </ul>
        }
    };
    let imprimer = Callback::new(move |_| {
        deplie.set(true);
        imprimer_page();
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Nouveautes liste=aide.nouveautes ecriture=ecriture/>
        <section class="mac-section" aria-labelledby="aide-parcours">
            <h2 id="aide-parcours">"Prendre l'ENT en main"</h2>
            <p class="texte-attenue">{phrase}</p>
            <VisiteGuidee parcours=parcours visite=visite ecriture=ecriture/>
            {move || liste(parcours.get_value(), true)}
        </section>
        <section class="mac-section" aria-labelledby="aide-toutes">
            <h2 id="aide-toutes">"Toutes les fiches"</h2>
            {move || liste(fiches.get_value(), false)}
        </section>
        <p class="mac-liens aide-sans-impression">
            <Bouton variante=Variante::Secondaire on_click=imprimer>"Imprimer les fiches"</Bouton>
        </p>
        <Taux taux=aide.taux/>
    }
}

/// Imprime après le rendu des fiches dépliées.
fn imprimer_page() {
    #[cfg(target_arch = "wasm32")]
    set_timeout(
        || {
            if let Some(w) = web_sys::window() {
                let _ = w.print();
            }
        },
        std::time::Duration::from_millis(120),
    );
}

#[component]
fn Nouveautes(liste: Vec<NouveauteVue>, ecriture: Ecriture) -> impl IntoView {
    liste
        .into_iter()
        .map(|n| {
            let code = StoredValue::new(code_nouveaute(&n.version));
            let nouvelle = !n.vue;
            let titre = format!("Nouveautés du {}", n.le.format("%d/%m/%Y"));
            let vu = Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().aide_marquer(&code.get_value(), true).await?;
                    Ok("C'est noté.".to_string())
                })
            });
            view! {
                <details class="mac-details aide-sans-impression" open=nouvelle>
                    <summary>{titre}</summary>
                    <ul>{n.notes.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
                    {nouvelle.then(|| view! {
                        <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=vu>"J'ai lu"</Bouton>
                    })}
                </details>
            }
        })
        .collect_view()
}

/// Pour la direction : où en est la prise en main, sans un seul nom (R-MSE18).
#[component]
fn Taux(taux: Vec<TauxAide>) -> impl IntoView {
    (!taux.is_empty()).then(|| {
        view! {
            <section class="mac-section aide-sans-impression" aria-labelledby="aide-taux">
                <h2 id="aide-taux">"Prise en main dans l'établissement"</h2>
                <p class="texte-attenue">
                    "Part des personnes qui ont lu au moins la moitié de leurs fiches. Aucun nom, et rien pour un groupe de moins de cinq personnes."
                </p>
                <ul class="ui-liste">
                    {taux.into_iter().map(|t| view! {
                        <li class="ui-ligne">
                            <span>{t.profil}</span>
                            <span>{format!("{} % de {} personnes", t.pour_cent, t.personnes)}</span>
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        }
    })
}

/// Donne le focus à un élément après le prochain rendu (navigateur seulement).
fn focaliser(id: &'static str) {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::wasm_bindgen::JsCast;
        set_timeout(
            move || {
                if let Some(el) = document()
                    .get_element_by_id(id)
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = el.focus();
                }
            },
            std::time::Duration::from_millis(60),
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

/// `/web/aide-activation` (MSE-247, MSE-249) : aide publique pour activer son compte. Aucune donnée n'est lue.
#[component]
pub fn PageAideActivation() -> impl IntoView {
    view! {
        <Title text="Activer mon compte"/>
        <EnTetePage
            titre="Activer mon compte".to_string()
            sous_titre="L'aide pour les familles, les élèves et les personnels.".to_string()
        />
        <section class="classe-section" aria-labelledby="aide-etapes">
            <h2 id="aide-etapes">"En trois étapes"</h2>
            <ol>
                <li>"Ouvrez le lien reçu par courriel. Il est valable 7 jours."</li>
                <li>"Choisissez un mot de passe que vous n'utilisez nulle part ailleurs."</li>
                <li>"Connectez-vous avec votre adresse et ce mot de passe."</li>
            </ol>
        </section>
        <section class="classe-section" aria-labelledby="aide-lien">
            <h2 id="aide-lien">"Le lien ne fonctionne plus, ou rien n'est arrivé"</h2>
            <p>"Utilisez « Mot de passe oublié » sur la page de connexion, ou demandez un nouveau message au secrétariat. Regardez aussi dans les courriers indésirables."</p>
            <p><a href="/mot-de-passe-oublie">"Mot de passe oublié"</a></p>
        </section>
        <section class="classe-section" aria-labelledby="aide-prudence">
            <h2 id="aide-prudence">"Restez prudent"</h2>
            <p>"Personne, ni l'établissement ni ScolIA, ne vous demandera votre mot de passe ou un code."</p>
        </section>
    }
}
