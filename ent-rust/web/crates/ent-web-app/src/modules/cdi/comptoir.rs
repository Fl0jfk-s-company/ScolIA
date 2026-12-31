//! Comptoir du CDI : lire une carte, voir l'identité minimale de l'emprunteur et ses prêts, prêter, prolonger, enregistrer
//! un retour. Le jeton de la carte n'est gardé que le temps de la transaction au comptoir (bouton « Terminer ») et n'est
//! jamais affiché ni journalisé. Plafonds, retards et dérogations sont jugés par le serveur ; une dérogation se motive.

use ent_types::cdi::{
    EmprunteurDto, EnregistrerRetourDto, OuvrirPretDto, PretDto, ETATS_EXEMPLAIRE,
};
use ent_types::cdi_demande::{RefuserDemandeDto, ReglagePretMobileDto};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;

use super::modele::{
    ligne_emprunteur, ligne_pret, nettoyer_code, nettoyer_jeton, ticket_de_pret, DroitsCdi,
};
use super::options_de;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[derive(Clone)]
struct Passage {
    jeton: String,
    /// Emprunteur retrouvé par son nom (le jeton est alors vide).
    personne: Option<uuid::Uuid>,
    emprunteur: EmprunteurDto,
    prets: Vec<PretDto>,
}

#[component]
pub fn Comptoir(droits: DroitsCdi) -> impl IntoView {
    let carte = RwSignal::new(String::new());
    let passage = RwSignal::new(None::<Passage>);
    let erreur = RwSignal::new(None::<String>);
    let en_lecture = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {}));
    // Relit l'emprunteur et ses prêts (après un prêt ou une prolongation) avec la carte ou la personne déjà connue.
    let relire = move |(jeton, personne): (String, Option<uuid::Uuid>)| {
        leptos::task::spawn_local(async move {
            match lire_emprunteur(&jeton, personne).await {
                // « Terminer » a pu être pressé entre-temps : le jeton ne revient pas.
                (Ok(emprunteur), Ok(prets)) if passage.get_untracked().is_some() => {
                    passage.set(Some(Passage {
                        jeton,
                        personne,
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
                match lire_emprunteur(&jeton, None).await {
                    (Ok(emprunteur), Ok(prets)) => passage.set(Some(Passage {
                        jeton,
                        personne: None,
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
    let choisir_personne = Callback::new(move |personne: uuid::Uuid| {
        erreur.set(None);
        en_lecture.set(true);
        leptos::task::spawn_local(async move {
            match lire_emprunteur("", Some(personne)).await {
                (Ok(emprunteur), Ok(prets)) => passage.set(Some(Passage {
                    jeton: String::new(),
                    personne: Some(personne),
                    emprunteur,
                    prets,
                })),
                (Err(e), _) | (_, Err(e)) => {
                    erreur.set(Some(crate::noyau::ecriture::message_echec(e)))
                }
            }
            en_lecture.set(false);
        });
    });
    view! {
        <Departs/>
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
                <RechercheNom choisir=choisir_personne/>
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
        <p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().cdi_appeler_adulte().await?;
                    Ok("La vie scolaire est prévenue.".to_string())
                })
            })>"Demander un adulte de la vie scolaire"</Bouton>
        </p>
        <Demandes droits=droits ecriture=ecriture version=RwSignal::new(0u32)/>
        <Retour ecriture=ecriture/>
        {droits.parametrer.then(|| view! { <Cartes ecriture=ecriture/> })}
    }
}

/// Les deux lectures du comptoir, par la carte ou par la personne.
async fn lire_emprunteur(
    jeton: &str,
    personne: Option<uuid::Uuid>,
) -> (
    Result<EmprunteurDto, ent_web_api::ApiError>,
    Result<Vec<PretDto>, ent_web_api::ApiError>,
) {
    let c = session::client();
    match personne {
        Some(p) => (
            c.cdi_emprunteur_personne(p).await,
            c.cdi_prets_personne(p).await,
        ),
        None => (
            c.cdi_emprunteur(jeton).await,
            c.cdi_prets_en_cours(jeton).await,
        ),
    }
}

/// CDI-147 : sans carte sous la main, retrouver l'emprunteur par son nom (personnes avec une carte active).
#[component]
fn RechercheNom(choisir: Callback<uuid::Uuid>) -> impl IntoView {
    let q = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let trouves = LocalResource::new(move || {
        let t = recherche.get();
        async move {
            if t.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            session::client().cdi_chercher_personnes(&t).await
        }
    });
    view! {
        <form on:submit=move |ev| { ev.prevent_default(); recherche.set(q.get_untracked()); }>
            <ChampTexte id="cdi-nom-q" libelle="Carte oubliée ? Nom de l'emprunteur (2 lettres au moins)" valeur=q genre="search"/>
            <Bouton soumettre=true variante=Variante::Secondaire>"Chercher par nom"</Bouton>
        </form>
        {move || match trouves.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|p| {
                        let nom = match p.prenom.as_deref().filter(|x| !x.is_empty()) {
                            Some(pr) => format!("{pr} {}", p.nom),
                            None => p.nom.clone(),
                        };
                        let (id, a_carte) = (p.personne_id, p.a_carte);
                        view! {
                            <li class="voy-ligne">
                                <span>{nom}</span>
                                {if a_carte {
                                    view! { <Bouton variante=Variante::Discret on_click=Callback::new(move |_| choisir.run(id))>"Choisir"</Bouton> }.into_any()
                                } else {
                                    view! { <span class="texte-attenue">"sans carte"</span> }.into_any()
                                }}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
            Some(Ok(_)) if !recherche.get().trim().is_empty() => view! { <p class="texte-attenue">"Aucune personne à ce nom."</p> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| trouves.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Émission et révocation des cartes d'emprunteur. Le code d'une carte émise n'est rendu qu'une fois : il est affiché
/// ici, jamais conservé, et disparaît dès qu'on ferme l'encadré.
#[component]
fn Cartes(ecriture: Ecriture) -> impl IntoView {
    let q = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let categorie = RwSignal::new("eleve_college".to_string());
    let emise = RwSignal::new(None::<(String, String)>);
    let trouves = LocalResource::new(move || {
        let t = recherche.get();
        async move {
            if t.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            session::client().cdi_chercher_personnes(&t).await
        }
    });
    let options: Vec<(String, String)> = [
        "eleve_college",
        "eleve_lycee",
        "eleve_interne",
        "personnel",
        "intervenant",
    ]
    .iter()
    .map(|c| ((*c).to_string(), super::modele::libelle_categorie(c)))
    .collect();
    view! {
        <section aria-labelledby="cdi-cartes">
            <h2 id="cdi-cartes" class="vs-section-titre">"Cartes d'emprunteur"</h2>
            <p class="texte-attenue">"Les catégories doivent d'abord être créées dans « Réglages »."</p>
            <form on:submit=move |ev| { ev.prevent_default(); recherche.set(q.get_untracked()); }>
                <ChampTexte id="cdi-cartes-q" libelle="Personne (2 lettres au moins du nom)" valeur=q genre="search"/>
                <Bouton soumettre=true>"Chercher"</Bouton>
            </form>
            <Selection id="cdi-cartes-cat" libelle="Catégorie de la carte" valeur=categorie options=options/>
            {move || emise.get().map(|(nom, jeton)| view! {
                <Alerte niveau=Niveau::Avertissement titre=format!("Carte émise pour {nom}. Ce code ne sera plus jamais affiché : imprimez-le maintenant en code-barres.")>
                    <p><code>{jeton}</code></p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| emise.set(None))>"J'ai imprimé la carte, effacer le code"</Bouton>
                </Alerte>
            })}
            {move || match trouves.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|p| {
                            let nom = match p.prenom.as_deref().filter(|x| !x.is_empty()) {
                                Some(pr) => format!("{pr} {}", p.nom),
                                None => p.nom.clone(),
                            };
                            let (id, a_carte, pour) = (p.personne_id, p.a_carte, nom.clone());
                            let texte = if a_carte { format!("{nom} · carte active") } else { nom };
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let cat = categorie.get_untracked();
                                        let pour = pour.clone();
                                        ecriture.lancer(async move {
                                            let c = session::client().cdi_emettre_carte(id, &cat).await?;
                                            emise.set(Some((pour, c.jeton)));
                                            trouves.refetch();
                                            Ok(if a_carte { "Nouvelle carte émise : l'ancienne est révoquée." } else { "Carte émise." }.to_string())
                                        })
                                    })>{if a_carte { "Remplacer la carte" } else { "Émettre une carte" }}</Bouton>
                                    {a_carte.then(|| view! {
                                        <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().cdi_revoquer_carte(id).await?;
                                                trouves.refetch();
                                                Ok("Carte révoquée.".to_string())
                                            })
                                        })>"Révoquer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| trouves.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

#[component]
fn FeuillePrets(
    passage: RwSignal<Option<Passage>>,
    ecriture: Ecriture,
    relire: Callback<(String, Option<uuid::Uuid>)>,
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
            let (jeton, personne) = (p.jeton.clone(), p.personne);
            let ticket = ticket_de_pret(&p.prets);
            view! {
                <p><a href=ticket download="ticket-de-pret.txt">"Ticket de prêt à imprimer"</a></p>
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
                                        relire.run((jeton, personne));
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
                            personne_id: p.personne,
                            code_barres: c,
                            derogation_motif: Some(d.trim().to_string()).filter(|t| !t.is_empty()),
                        };
                        let interne = interne.get_untracked();
                        let (jeton, personne) = (p.jeton, p.personne);
                        ecriture.lancer(async move {
                            let pret = if interne {
                                session::client().cdi_ouvrir_pret_internat(&corps).await?
                            } else {
                                session::client().cdi_ouvrir_pret(&corps).await?
                            };
                            code.set(String::new());
                            derogation.set(String::new());
                            relire.run((jeton, personne));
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

/// CDI-162 : les prêts demandés depuis un téléphone, à valider document en main.
#[component]
fn Demandes(droits: DroitsCdi, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_demandes_pret().await }
    });
    let actif = RwSignal::new(false);
    leptos::task::spawn_local(async move {
        if let Ok(r) = session::client().cdi_reglage_pret_mobile().await {
            actif.try_set(r.pret_mobile);
        }
    });
    let relire = move || version.try_update(|v| *v += 1);
    view! {
        <section aria-labelledby="cdi-demandes">
            <h3 id="cdi-demandes" class="vs-section-titre">"Demandes faites au téléphone"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des demandes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune demande en attente."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|d| {
                            let id = d.id;
                            let qui = d.emprunteur.unwrap_or_default();
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{qui} : {} (code {})", d.titre, d.code_barres)}</span>
                                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().cdi_valider_demande(id).await?;
                                            relire();
                                            Ok("Prêt enregistré.".to_string())
                                        })
                                    })>"Valider"</Bouton>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            let motif = "Passez au comptoir.".to_string();
                                            session::client().cdi_refuser_demande(id, &RefuserDemandeDto { motif }).await?;
                                            relire();
                                            Ok("Demande refusée.".to_string())
                                        })
                                    })>"Refuser"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { relire(); })>"Actualiser"</Bouton>
            {droits.parametrer.then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                    let pret_mobile = !actif.get_untracked();
                    ecriture.lancer(async move {
                        session::client().cdi_regler_pret_mobile(&ReglagePretMobileDto { pret_mobile }).await?;
                        actif.try_set(pret_mobile);
                        Ok("Réglage enregistré.".to_string())
                    })
                })>{move || if actif.get() { "Ne plus accepter les demandes au téléphone" } else { "Accepter les demandes au téléphone" }}</Bouton>
            })}
        </section>
    }
}

/// Élèves partis ou sur le départ avec des documents : à récupérer, sans rien bloquer.
#[component]
fn Departs() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().cdi_departs().await });
    move || match liste.get() {
        Some(Ok(l)) if !l.is_empty() => view! {
            <details>
                <summary>{format!("Départs avec des documents à rendre : {}", l.len())}</summary>
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|d| view! {
                        <li>{format!(
                            "{} {}{} : {} document(s), départ le {}",
                            d.prenom,
                            d.nom,
                            d.classe.map(|c| format!(" ({c})")).unwrap_or_default(),
                            d.en_cours,
                            d.date_sortie.format("%d/%m/%Y"),
                        )}</li>
                    }).collect_view()}
                </ul>
            </details>
        }
        .into_any(),
        _ => ().into_any(),
    }
}
