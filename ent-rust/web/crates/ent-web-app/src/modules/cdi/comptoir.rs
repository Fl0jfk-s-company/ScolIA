//! Comptoir du CDI : lire une carte, voir l'identité minimale de l'emprunteur et ses prêts, prêter, prolonger, enregistrer
//! un retour. Le jeton de la carte n'est gardé que le temps de la transaction au comptoir (bouton « Terminer ») et n'est
//! jamais affiché ni journalisé. Plafonds, retards et dérogations sont jugés par le serveur ; une dérogation se motive.

use ent_types::cdi::{
    EmprunteurDto, EnregistrerRetourDto, OuvrirPretDto, PretDto, ETATS_EXEMPLAIRE,
};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;

use super::modele::{ligne_emprunteur, ligne_pret, nettoyer_code, nettoyer_jeton, DroitsCdi};
use super::options_de;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

#[derive(Clone)]
struct Passage {
    jeton: String,
    emprunteur: EmprunteurDto,
    prets: Vec<PretDto>,
}

#[component]
pub fn Comptoir(droits: DroitsCdi) -> impl IntoView {
    let _ = droits;
    let carte = RwSignal::new(String::new());
    let passage = RwSignal::new(None::<Passage>);
    let erreur = RwSignal::new(None::<String>);
    let en_lecture = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {}));
    // Relit l'emprunteur et ses prêts (après un prêt ou une prolongation) avec le jeton déjà lu.
    let relire = move |jeton: String| {
        leptos::task::spawn_local(async move {
            let c = session::client();
            match (
                c.cdi_emprunteur(&jeton).await,
                c.cdi_prets_en_cours(&jeton).await,
            ) {
                // « Terminer » a pu être pressé entre-temps : le jeton ne revient pas.
                (Ok(emprunteur), Ok(prets)) if passage.get_untracked().is_some() => {
                    passage.set(Some(Passage {
                        jeton,
                        emprunteur,
                        prets,
                    }))
                }
                (Err(e), _) | (_, Err(e)) => {
                    erreur.set(Some(crate::noyau::ecriture::message_echec(e)))
                }
                _ => {}
            }
        });
    };
    let lire_carte = Callback::new(move |_| match nettoyer_jeton(&carte.get_untracked()) {
        Err(m) => erreur.set(Some(m)),
        Ok(jeton) => {
            erreur.set(None);
            en_lecture.set(true);
            carte.set(String::new());
            leptos::task::spawn_local(async move {
                let c = session::client();
                match (
                    c.cdi_emprunteur(&jeton).await,
                    c.cdi_prets_en_cours(&jeton).await,
                ) {
                    (Ok(emprunteur), Ok(prets)) => passage.set(Some(Passage {
                        jeton,
                        emprunteur,
                        prets,
                    })),
                    (Err(e), _) | (_, Err(e)) => {
                        erreur.set(Some(crate::noyau::ecriture::message_echec(e)))
                    }
                }
                en_lecture.set(false);
            });
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="cdi-carte">
            <h2 id="cdi-carte" class="vs-section-titre">"Emprunteur"</h2>
            {move || passage.get().is_none().then(|| view! {
                <form on:submit=move |ev| { ev.prevent_default(); lire_carte.run(()); }>
                    <ChampTexte
                        id="cdi-carte-jeton"
                        libelle="Carte de l'emprunteur (passez-la devant le lecteur)"
                        valeur=carte
                        genre="password"
                        autocomplete="new-password"
                    />
                    <Bouton soumettre=true en_cours=en_lecture>"Identifier l'emprunteur"</Bouton>
                </form>
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || en_lecture.get().then(|| view! { <Squelette lignes=2 libelle="Lecture de la carte…"/> })}
            {move || passage.get().map(|p| {
                let resume = ligne_emprunteur(&p.emprunteur);
                let alerte = p.emprunteur.en_retard > 0;
                view! {
                    <p role="status"><strong>{resume}</strong></p>
                    {alerte.then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre="Cet emprunteur a des documents en retard. Un nouveau prêt peut demander une dérogation motivée."/>
                    })}
                    <FeuillePrets passage=passage ecriture=ecriture relire=Callback::new(relire)/>
                    <p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            passage.set(None);
                            erreur.set(None);
                        })>"Terminer et effacer la carte"</Bouton>
                    </p>
                }
            })}
        </section>
        <Retour ecriture=ecriture/>
    }
}

#[component]
fn FeuillePrets(
    passage: RwSignal<Option<Passage>>,
    ecriture: Ecriture,
    relire: Callback<String>,
) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let derogation = RwSignal::new(String::new());
    let interne = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    view! {
        <h3 class="vs-section-titre">"Prêts en cours"</h3>
        {move || {
            let Some(p) = passage.get() else { return ().into_any(); };
            if p.prets.is_empty() {
                return view! { <p class="texte-attenue">"Aucun prêt en cours."</p> }.into_any();
            }
            let jeton = p.jeton.clone();
            view! {
                <ul class="voy-liste voy-liste--simple">
                    {p.prets.into_iter().map(|pret| {
                        let (id, texte) = (pret.id, ligne_pret(&pret));
                        let jeton = jeton.clone();
                        view! {
                            <li class="voy-ligne">
                                <span>{texte}</span>
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    let jeton = jeton.clone();
                                    ecriture.lancer(async move {
                                        session::client().cdi_prolonger(id).await?;
                                        relire.run(jeton);
                                        Ok("Prêt prolongé.".to_string())
                                    })
                                })>"Prolonger"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        <h3 class="vs-section-titre">"Nouveau prêt"</h3>
        <form on:submit=move |ev| ev.prevent_default()>
            <ChampTexte id="cdi-pret-code" libelle="Code-barres du document (scannez-le)" valeur=code/>
            <ChampTexte id="cdi-pret-derogation" libelle="Motif de dérogation (seulement si le serveur le demande : retard, maximum atteint)" valeur=derogation/>
            <ent_web_ui::Case id="cdi-pret-internat" libelle="Prêt à l'internat (mêmes règles, canal distinct)" coche=interne/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton soumettre=true en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Some(p) = passage.get_untracked() else { return; };
                match nettoyer_code(&code.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(c) => {
                        erreur.set(None);
                        let d = derogation.get_untracked();
                        let corps = OuvrirPretDto {
                            jeton: p.jeton.clone(),
                            code_barres: c,
                            derogation_motif: Some(d.trim().to_string()).filter(|t| !t.is_empty()),
                        };
                        let interne = interne.get_untracked();
                        let jeton = p.jeton;
                        ecriture.lancer(async move {
                            let pret = if interne {
                                session::client().cdi_ouvrir_pret_internat(&corps).await?
                            } else {
                                session::client().cdi_ouvrir_pret(&corps).await?
                            };
                            code.set(String::new());
                            derogation.set(String::new());
                            relire.run(jeton);
                            Ok(format!("Prêt enregistré, à rendre le {}.", super::modele::date_fr(pret.echeance)))
                        })
                    }
                }
            })>"Enregistrer le prêt"</Bouton>
        </form>
    }
}

#[component]
fn Retour(ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let etat = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cdi-retour">
            <h2 id="cdi-retour" class="vs-section-titre">"Retour d'un document"</h2>
            <p class="texte-attenue">"Le retour ne demande pas la carte : scannez le document."</p>
            <form on:submit=move |ev| ev.prevent_default()>
                <ChampTexte id="cdi-retour-code" libelle="Code-barres du document rendu" valeur=code/>
                <Selection id="cdi-retour-etat" libelle="État constaté" valeur=etat options=options_de(ETATS_EXEMPLAIRE, Some("Inchangé"))/>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match nettoyer_code(&code.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(c) => {
                            erreur.set(None);
                            let e = etat.get_untracked();
                            let corps = EnregistrerRetourDto { code_barres: c, etat: Some(e).filter(|t| !t.is_empty()) };
                            ecriture.lancer(async move {
                                let r = session::client().cdi_retour(&corps).await?;
                                code.set(String::new());
                                Ok(match (r.resultat.as_str(), r.en_retard) {
                                    ("rendu", true) => "Document rendu, avec retard.".to_string(),
                                    ("rendu", false) => "Document rendu.".to_string(),
                                    _ => "Ce document n'était pas prêté : retour consigné comme anomalie, rien n'est bloqué.".to_string(),
                                })
                            })
                        }
                    }
                })>"Enregistrer le retour"</Bouton>
            </form>
        </section>
    }
}
