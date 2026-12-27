//! Portail du CDI (socle 45, BIB10 et BIB13) : sélections, avis (modérés avant que quiconque les lise), listes
//! personnelles, suggestions d'achat et « mes données ». Ouvert au personnel du CDI et aux élèves ; le serveur juge.

use ent_types::cdi_portail::*;
use ent_web_api::ApiError;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, OptionSegment, Segmente, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::date_fr;
use super::projets::{Commandes, MesProjets, Projets};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PagePortailCdi() -> impl IntoView {
    view! {
        <Title text="Portail du CDI"/>
        <EnTetePage
            surtitre="CDI".to_string()
            titre="Portail documentaire".to_string()
            sous_titre="Sélections, avis, listes, suggestions et projets.".to_string()
        />
        <Portail/>
    }
}

#[component]
pub fn Portail() -> impl IntoView {
    let profil = LocalResource::new(|| async { session::client().cdi_portail_profil().await });
    view! {
        {move || match profil.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du portail…"/> }.into_any(),
            Some(Err(ApiError::Conflit(_))) => view! { <p class="texte-attenue">"Le CDI n'est pas encore ouvert dans votre établissement."</p> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| profil.refetch())/> }.into_any(),
            Some(Ok(p)) => view! { <Rubriques profil=p/> }.into_any(),
        }}
    }
}

#[component]
fn Rubriques(profil: ProfilPortailDto) -> impl IntoView {
    let section = RwSignal::new("selections".to_string());
    let parametrer = use_droits_moteur().get_untracked().a("cdi.parametrer");
    let mut choix = vec![
        ("selections", "Sélections"),
        ("avis", "Avis"),
        ("listes", "Mes listes"),
        ("suggestions", "Suggestions"),
        ("projets", "Projets"),
    ];
    if profil.moderateur {
        choix.push(("commandes", "Commandes"));
    }
    choix.push(("donnees", "Mes données"));
    if parametrer {
        choix.push(("reglages", "Réglages du portail"));
    }
    let options: Vec<OptionSegment> = choix
        .iter()
        .map(|(c, l)| OptionSegment::new(*c, *l))
        .collect();
    view! {
        <Segmente nom="cdi-portail" legende="Portail" options=options valeur=section/>
        {move || {
            let p = profil.clone();
            match section.get().as_str() {
                "avis" => view! { <Avis profil=p/> }.into_any(),
                "listes" => view! { <Listes/> }.into_any(),
                "suggestions" => view! { <Suggestions profil=p/> }.into_any(),
                "projets" => if p.personnel {
                    view! { <Projets profil=p/> }.into_any()
                } else {
                    view! { <MesProjets/> }.into_any()
                },
                "commandes" => view! { <Commandes/> }.into_any(),
                "donnees" => view! { <MesDonnees/> }.into_any(),
                "reglages" => view! { <ReglagesPortail reglages=p.reglages/> }.into_any(),
                _ => view! { <Selections profil=p/> }.into_any(),
            }
        }}
    }
}

/// Recherche d'un document du fonds ; `on_choisi` reçoit la notice et son titre.
#[component]
pub(crate) fn ChercherNotice(
    #[prop(into)] id: String,
    on_choisi: Callback<(Uuid, String)>,
) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let resultats = RwSignal::new(Vec::<NoticePortailDto>::new());
    let erreur = RwSignal::new(None::<String>);
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = texte.get_untracked();
        leptos::task::spawn_local(async move {
            match session::client().cdi_portail_notices(&q).await {
                Ok(l) => {
                    erreur.try_set(l.is_empty().then(|| "Aucun document trouvé.".to_string()));
                    resultats.try_set(l);
                }
                Err(e) => {
                    erreur.try_set(Some(e.to_string()));
                }
            }
        });
    };
    view! {
        <form class="dis-ligne" role="search" on:submit=chercher>
            <ChampTexte id=id libelle="Titre ou auteur" valeur=texte/>
            <button type="submit" class="ui-btn ui-btn--secondaire">"Chercher"</button>
        </form>
        {move || erreur.get().map(|m| view! { <p class="texte-attenue">{m}</p> })}
        <ul class="voy-liste voy-liste--simple">
            {move || resultats.get().into_iter().map(|n| {
                let (nid, titre) = (n.id, n.titre.clone());
                let ligne = if n.auteurs.is_empty() {
                    format!("{} ({} disponible(s) sur {})", n.titre, n.disponibles, n.exemplaires)
                } else {
                    format!("{} — {} ({} disponible(s) sur {})", n.titre, n.auteurs, n.disponibles, n.exemplaires)
                };
                view! {
                    <li class="voy-ligne">
                        <span>{ligne}</span>
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                            resultats.set(Vec::new());
                            on_choisi.run((nid, titre.clone()));
                        })>"Choisir"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Selections(profil: ProfilPortailDto) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouverte = RwSignal::new(None::<Uuid>);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_selections().await }
    });
    let titre = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let creer = move |_| {
        let n = NouvelleSelectionDto {
            titre: titre.get_untracked(),
            description: description.get_untracked(),
        };
        ecriture.lancer(async move {
            let s = session::client().cdi_creer_selection(&n).await?;
            titre.try_set(String::new());
            description.try_set(String::new());
            ouverte.try_set(Some(s.id));
            Ok("Sélection créée (brouillon).".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {profil.peut_creer_selection.then(|| view! {
            <section aria-labelledby="cdi-nouvelle-selection">
                <h3 id="cdi-nouvelle-selection" class="vs-section-titre">"Nouvelle sélection"</h3>
                <ChampTexte id="cdi-sel-titre" libelle="Titre" valeur=titre/>
                <ChampTexte id="cdi-sel-desc" libelle="Présentation (facultatif)" valeur=description/>
                <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Créer"</Bouton>
            </section>
        })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des sélections…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune sélection" message="Les sélections du CDI apparaîtront ici."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|s| {
                        let id = s.id;
                        view! {
                            <li class="voy-ligne">
                                <p>
                                    <strong>{s.titre.clone()}</strong>
                                    {format!(" · {} document(s)", s.documents)}
                                    {(!s.publiee).then(|| view! { <Badge libelle="Brouillon" ton=TonEtat::Avertissement/> })}
                                </p>
                                {(!s.description.is_empty()).then(|| view! { <p>{s.description.clone()}</p> })}
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    ouverte.update(|o| *o = if *o == Some(id) { None } else { Some(id) })
                                })>"Voir"</Bouton>
                                {move || (ouverte.get() == Some(id)).then(|| view! { <DetailSelection id=id ecriture=ecriture version=version/> })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn DetailSelection(id: Uuid, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let detail = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_selection(id).await }
    });
    let ajouter = Callback::new(move |(notice_id, _): (Uuid, String)| {
        let a = AjouterDocumentDto {
            notice_id,
            commentaire: String::new(),
        };
        ecriture.lancer(async move {
            session::client().cdi_selection_ajouter(id, &a).await?;
            Ok("Document ajouté.".to_string())
        });
    });
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => {
                let modifiable = d.selection.modifiable;
                let publiee = d.selection.publiee;
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {d.documents.into_iter().map(|x| {
                            let notice = x.notice_id;
                            view! {
                                <li class="voy-ligne">
                                    <span>{x.titre}</span>
                                    {modifiable.then(|| view! {
                                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().cdi_selection_retirer_document(id, notice).await?;
                                                Ok("Document retiré.".to_string())
                                            })
                                        })>"Retirer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    {modifiable.then(|| view! {
                        <ChercherNotice id=format!("cdi-sel-q-{id}") on_choisi=ajouter/>
                        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cdi_selection_publier(id, !publiee).await?;
                                Ok(if publiee { "Sélection repassée en brouillon.".to_string() } else { "Sélection publiée.".to_string() })
                            })
                        })>{if publiee { "Dépublier" } else { "Publier" }}</Bouton>
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cdi_selection_retirer(id).await?;
                                Ok("Sélection retirée.".to_string())
                            })
                        })>"Supprimer la sélection"</Bouton>
                    })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Avis(profil: ProfilPortailDto) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let choisie = RwSignal::new(None::<(Uuid, String)>);
    let actifs = profil.reglages.avis_actifs;
    let anonymes = profil.reglages.avis_anonymes;
    let eleve = profil.eleve;
    view! {
        <RetourEcriture ecriture=ecriture/>
        {(!actifs).then(|| view! { <p class="texte-attenue">"Les avis ne sont pas ouverts dans cet établissement."</p> })}
        {profil.moderateur.then(|| view! { <Moderation version=version ecriture=ecriture/> })}
        {eleve.then(|| view! { <MesAvis version=version ecriture=ecriture/> })}
        <h3 class="vs-section-titre">"Les avis sur un document"</h3>
        <ChercherNotice id="cdi-avis-q" on_choisi=Callback::new(move |n| choisie.set(Some(n)))/>
        {move || choisie.get().map(|(id, titre)| view! {
            <h4>{titre}</h4>
            <AvisPublies notice=id version=version/>
            {(eleve && actifs).then(|| view! { <Ecrire notice=id anonymes=anonymes ecriture=ecriture/> })}
        })}
    }
}

#[component]
fn AvisPublies(notice: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let avis = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_avis_publies(notice).await }
    });
    view! {
        {move || match avis.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des avis…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| avis.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun avis publié."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|a| view! {
                        <li class="voy-ligne">
                            <p>{a.texte}</p>
                            <p class="texte-attenue">{a.signature}{a.coup_de_coeur.then_some(" · coup de cœur")}</p>
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Ecrire(notice: Uuid, anonymes: bool, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let coup = RwSignal::new(false);
    let anonyme = RwSignal::new(false);
    let envoyer = move |_| {
        let a = DeposerAvisDto {
            texte: texte.get_untracked(),
            coup_de_coeur: coup.get_untracked(),
            anonyme: anonyme.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().cdi_deposer_avis(notice, &a).await?;
            texte.try_set(String::new());
            Ok("Avis envoyé : il sera visible après relecture par le CDI.".to_string())
        });
    };
    view! {
        <ZoneTexte id="cdi-avis-texte" libelle="Mon avis (relu avant d'être publié)" valeur=texte/>
        <Case id="cdi-avis-coup" libelle="Coup de cœur" coche=coup/>
        {anonymes.then(|| view! { <Case id="cdi-avis-anonyme" libelle="Signer « Un élève »" coche=anonyme/> })}
        <Bouton variante=Variante::Primaire on_click=Callback::new(envoyer)>"Envoyer mon avis"</Bouton>
    }
}

fn statut_avis(s: &str) -> &'static str {
    match s {
        "publie" => "Publié",
        "refuse" => "Non publié",
        _ => "En attente de relecture",
    }
}

#[component]
fn MesAvis(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let avis = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_mes_avis().await }
    });
    view! {
        <h3 class="vs-section-titre">"Mes avis"</h3>
        {move || match avis.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| avis.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Vous n'avez pas encore écrit d'avis."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|a| {
                        let id = a.id;
                        view! {
                            <li class="voy-ligne">
                                <p><strong>{a.titre}</strong>{format!(" · {}", statut_avis(&a.statut))}</p>
                                <p>{a.texte}</p>
                                {a.motif_refus.map(|m| view! { <p>{format!("Motif : {m}")}</p> })}
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().cdi_supprimer_avis(id).await?;
                                        Ok("Avis supprimé.".to_string())
                                    })
                                })>"Supprimer"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Moderation(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let file = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_avis_a_moderer().await }
    });
    view! {
        <h3 class="vs-section-titre">"Avis à relire"</h3>
        {move || match file.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Rien à relire."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|a| view! { <ARelire a=a ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn ARelire(a: AvisDto, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let motif = RwSignal::new(String::new());
    let lu = StoredValue::new(a.texte.clone());
    let juger = move |publier: bool| {
        let m = ModererAvisDto {
            publier,
            motif: motif.get_untracked(),
            texte_lu: lu.get_value(),
        };
        ecriture.lancer(async move {
            session::client().cdi_moderer_avis(id, &m).await?;
            Ok(if publier {
                "Avis publié.".to_string()
            } else {
                "Avis refusé.".to_string()
            })
        });
    };
    view! {
        <li class="voy-ligne">
            <p><strong>{a.titre}</strong>{a.auteur.map(|n| format!(" · {n}"))}</p>
            <p>{a.texte}</p>
            <ChampTexte id=format!("cdi-refus-{id}") libelle="Motif (obligatoire pour refuser)" valeur=motif/>
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| juger(true))>"Publier"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| juger(false))>"Refuser"</Bouton>
        </li>
    }
}

#[component]
fn Listes() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let listes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_listes().await }
    });
    let titre = RwSignal::new(String::new());
    let creer = move |_| {
        let t = titre.get_untracked();
        ecriture.lancer(async move {
            session::client().cdi_creer_liste(&t).await?;
            titre.try_set(String::new());
            Ok("Liste créée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <p class="texte-attenue">"Vos listes ne sont visibles que de vous."</p>
        <ChampTexte id="cdi-liste-titre" libelle="Nouvelle liste" valeur=titre/>
        <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Créer"</Bouton>
        {move || match listes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos listes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| listes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune liste" message="Créez une liste pour garder les documents à lire."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|x| view! { <UneListe x=x ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn UneListe(x: ListeDto, ecriture: Ecriture) -> impl IntoView {
    let id = x.id;
    let ajout = RwSignal::new(false);
    let ajouter = Callback::new(move |(notice, _): (Uuid, String)| {
        ecriture.lancer(async move {
            session::client().cdi_ajouter_a_liste(id, notice).await?;
            Ok("Ajouté à la liste.".to_string())
        });
    });
    view! {
        <li class="voy-ligne">
            <h3 class="vs-section-titre">{x.titre}</h3>
            <ul class="voy-liste voy-liste--simple">
                {x.documents.into_iter().map(|d| {
                    let notice = d.notice_id;
                    view! {
                        <li class="voy-ligne">
                            <span>{d.titre}</span>
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().cdi_retirer_de_liste(id, notice).await?;
                                    Ok("Retiré de la liste.".to_string())
                                })
                            })>"Retirer"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ajout.update(|a| *a = !*a))>"Ajouter un document"</Bouton>
            {move || ajout.get().then(|| view! { <ChercherNotice id=format!("cdi-liste-q-{id}") on_choisi=ajouter/> })}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().cdi_supprimer_liste(id).await?;
                    Ok("Liste supprimée.".to_string())
                })
            })>"Supprimer la liste"</Bouton>
        </li>
    }
}

fn statut_suggestion(s: &str) -> &'static str {
    match s {
        "retenue" => "Retenue",
        "commandee" => "Commandée",
        "refusee" => "Non retenue",
        _ => "En attente",
    }
}

#[component]
fn Suggestions(profil: ProfilPortailDto) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_suggestions().await }
    });
    let titre = RwSignal::new(String::new());
    let auteur = RwSignal::new(String::new());
    let isbn = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let envoyer = move |_| {
        let n = NouvelleSuggestionDto {
            titre: titre.get_untracked(),
            auteur_ouvrage: auteur.get_untracked(),
            isbn: isbn.get_untracked(),
            motif: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().cdi_suggerer(&n).await?;
            for s in [titre, auteur, isbn, motif] {
                s.try_set(String::new());
            }
            Ok("Suggestion envoyée.".to_string())
        });
    };
    let moderateur = profil.moderateur;
    view! {
        <RetourEcriture ecriture=ecriture/>
        {profil.peut_suggerer.then(|| view! {
            <section aria-labelledby="cdi-suggerer">
                <h3 id="cdi-suggerer" class="vs-section-titre">"Suggérer un achat"</h3>
                <ChampTexte id="cdi-sug-titre" libelle="Titre" valeur=titre/>
                <ChampTexte id="cdi-sug-auteur" libelle="Auteur (facultatif)" valeur=auteur/>
                <ChampTexte id="cdi-sug-isbn" libelle="ISBN (facultatif)" valeur=isbn/>
                <ChampTexte id="cdi-sug-motif" libelle="Pourquoi ? (facultatif)" valeur=motif/>
                <Bouton variante=Variante::Primaire on_click=Callback::new(envoyer)>"Envoyer"</Bouton>
            </section>
        })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des suggestions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune suggestion" message="Rien pour le moment."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|s| view! { <UneSuggestion s=s moderateur=moderateur ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn UneSuggestion(s: SuggestionDto, moderateur: bool, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let statut = RwSignal::new("retenue".to_string());
    let reponse = RwSignal::new(String::new());
    let repondre = move |_| {
        let r = RepondreSuggestionDto {
            statut: statut.get_untracked(),
            reponse: reponse.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().cdi_repondre_suggestion(id, &r).await?;
            Ok("Réponse enregistrée.".to_string())
        });
    };
    let traitable = moderateur && s.statut != "commandee";
    view! {
        <li class="voy-ligne">
            <p>
                <strong>{s.titre.clone()}</strong>
                {format!(" · {} · {}", statut_suggestion(&s.statut), date_fr(s.cree_le.date_naive()))}
                {s.auteur.clone().map(|n| format!(" · {n}"))}
            </p>
            {(!s.motif.is_empty()).then(|| view! { <p>{s.motif.clone()}</p> })}
            {s.reponse.clone().map(|r| view! { <p>{format!("Réponse du CDI : {r}")}</p> })}
            {traitable.then(|| view! {
                <Selection id=format!("cdi-sug-statut-{id}") libelle="Décision" valeur=statut
                    options={vec![("retenue".to_string(), "Retenue".to_string()), ("refusee".to_string(), "Non retenue".to_string())]}/>
                <ChampTexte id=format!("cdi-sug-rep-{id}") libelle="Réponse (obligatoire)" valeur=reponse/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(repondre)>"Répondre"</Bouton>
            })}
        </li>
    }
}

/// BIB13 : tout ce que le CDI détient sur le compte, avec le fichier à télécharger.
#[component]
fn MesDonnees() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().cdi_mes_donnees().await });
    view! {
        <p>
            <a class="ui-btn ui-btn--secondaire" download="mes-donnees-cdi.json" href="/web/api/cdi/moi/donnees">
                "Télécharger mes données (fichier)"
            </a>
        </p>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos données…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(d)) => {
                let rubriques: Vec<(&'static str, Vec<String>)> = vec![
                    ("Prêts encore rattachés à vous", d.prets.iter().map(|p| format!("{} ({}) · à rendre le {}", p.titre, p.etat, date_fr(p.echeance))).collect()),
                    ("Réservations", d.reservations),
                    ("Cartes d'emprunteur", d.cartes),
                    ("Manuels", d.manuels),
                    ("Séries de classe", d.series_classe),
                    ("Présences au CDI", d.venues.iter().map(|v| format!("{} · {}", date_fr(v.jour), v.statut)).collect()),
                    ("Avis", d.avis.iter().map(|a| format!("{} · {}", a.titre, statut_avis(&a.statut))).collect()),
                    ("Listes", d.listes.iter().map(|l| format!("{} ({} document(s))", l.titre, l.documents.len())).collect()),
                    ("Suggestions", d.suggestions.iter().map(|s| format!("{} · {}", s.titre, statut_suggestion(&s.statut))).collect()),
                    ("Sélections rédigées", d.selections),
                    ("Projets", d.projets),
                ];
                view! {
                    {rubriques.into_iter().map(|(titre, lignes)| view! {
                        <section>
                            <h3 class="vs-section-titre">{titre}</h3>
                            {if lignes.is_empty() {
                                view! { <p class="texte-attenue">"Rien."</p> }.into_any()
                            } else {
                                view! { <ul>{lignes.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul> }.into_any()
                            }}
                        </section>
                    }).collect_view()}
                }.into_any()
            }
        }}
    }
}

#[component]
fn ReglagesPortail(reglages: ReglagesPortailDto) -> impl IntoView {
    let avis = RwSignal::new(reglages.avis_actifs);
    let anonymes = RwSignal::new(reglages.avis_anonymes);
    let suggestions = RwSignal::new(reglages.suggestions_eleves);
    let selections = RwSignal::new(reglages.selections_personnels);
    let projets = RwSignal::new(reglages.inscriptions_projets_personnels);
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let enregistrer = move |_| {
        let r = ReglagesPortailDto {
            avis_actifs: avis.get_untracked(),
            avis_anonymes: anonymes.get_untracked(),
            suggestions_eleves: suggestions.get_untracked(),
            selections_personnels: selections.get_untracked(),
            inscriptions_projets_personnels: projets.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().cdi_portail_regler(&r).await?;
            Ok("Réglages enregistrés.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Case id="cdi-reg-avis" libelle="Avis d'élèves (relus avant publication)" coche=avis/>
        <Case id="cdi-reg-anonymes" libelle="Un élève peut signer « Un élève »" coche=anonymes/>
        <Case id="cdi-reg-suggestions" libelle="Les élèves peuvent suggérer des achats" coche=suggestions/>
        <Case id="cdi-reg-selections" libelle="Tout le personnel peut créer des sélections" coche=selections/>
        <Case id="cdi-reg-projets" libelle="Tout le personnel peut inscrire des élèves à un projet" coche=projets/>
        <Bouton variante=Variante::Primaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
    }
}
