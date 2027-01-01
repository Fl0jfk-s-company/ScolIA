//! Projets du CDI et leurs inscrits, paniers de commande et réception (socle 45, BIB11). Aucun lien avec la comptabilité.

use ent_types::cdi_portail::ProfilPortailDto;
use ent_types::cdi_projets::*;
use ent_web_ui::{Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{date_fr, prix_en_centimes};
use super::options_de;
use super::portail::ChercherNotice;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle_nature_projet(code: &str) -> String {
    NATURES_PROJET
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

fn periode(p: &ProjetDto) -> String {
    match (p.debut, p.fin) {
        (Some(d), Some(f)) => format!(" · du {} au {}", date_fr(d), date_fr(f)),
        (Some(d), None) => format!(" · à partir du {}", date_fr(d)),
        (None, Some(f)) => format!(" · jusqu'au {}", date_fr(f)),
        (None, None) => String::new(),
    }
}

fn lire_date(t: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").ok()
}

#[component]
pub fn MesProjets() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().cdi_mes_projets().await });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos projets…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun projet" message="Vous n'êtes inscrit à aucun projet du CDI."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|p| view! {
                        <li class="voy-ligne">
                            <p><strong>{p.titre.clone()}</strong>{format!(" · {}{}", libelle_nature_projet(&p.nature), periode(&p))}</p>
                            {(!p.description.is_empty()).then(|| view! { <p>{p.description.clone()}</p> })}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
pub fn Projets(profil: ProfilPortailDto) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvert = RwSignal::new(None::<Uuid>);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_projets().await }
    });
    let titre = RwSignal::new(String::new());
    let nature = RwSignal::new("presse".to_string());
    let description = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let creer = move |_| {
        let n = NouveauProjetDto {
            titre: titre.get_untracked(),
            nature: nature.get_untracked(),
            description: description.get_untracked(),
            debut: lire_date(&debut.get_untracked()),
            fin: lire_date(&fin.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().cdi_creer_projet(&n).await?;
            titre.try_set(String::new());
            description.try_set(String::new());
            Ok("Projet créé.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {profil.moderateur.then(|| view! {
            <section aria-labelledby="cdi-nouveau-projet">
                <h3 id="cdi-nouveau-projet" class="vs-section-titre">"Nouveau projet"</h3>
                <ChampTexte id="cdi-projet-titre" libelle="Titre" valeur=titre/>
                <Selection id="cdi-projet-nature" libelle="Nature" valeur=nature options={options_de(&NATURES_PROJET, None)}/>
                <ChampTexte id="cdi-projet-desc" libelle="Présentation (facultatif)" valeur=description/>
                <ChampTexte id="cdi-projet-debut" libelle="Début" valeur=debut genre="date"/>
                <ChampTexte id="cdi-projet-fin" libelle="Fin" valeur=fin genre="date"/>
                <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Créer"</Bouton>
            </section>
        })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des projets…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun projet" message="Aucun projet du CDI pour le moment."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|p| {
                        let (id, gere) = (p.id, p.gere_inscrits);
                        view! {
                            <li class="voy-ligne">
                                <p>
                                    <strong>{p.titre.clone()}</strong>
                                    {format!(" · {}{} · {} inscrit(s)", libelle_nature_projet(&p.nature), periode(&p), p.inscrits)}
                                    {p.clos.then(|| view! { <Badge libelle="Clos" ton=TonEtat::Neutre/> })}
                                </p>
                                {gere.then(|| view! {
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                        ouvert.update(|o| *o = if *o == Some(id) { None } else { Some(id) })
                                    })>"Élèves inscrits"</Bouton>
                                })}
                                {move || (ouvert.get() == Some(id)).then(|| view! { <Inscrits id=id version=version ecriture=ecriture/> })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Inscrits(id: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let detail = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_projet(id).await }
    });
    let texte = RwSignal::new(String::new());
    let resultats = RwSignal::new(Vec::<(Uuid, String)>::new());
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = texte.get_untracked();
        if q.trim().is_empty() {
            ecriture.manque("Saisissez quelques lettres à chercher.");
            return;
        }
        leptos::task::spawn_local(async move {
            match session::client().messagerie_chercher_eleves(&q).await {
                Ok(l) => {
                    resultats.try_set(
                        l.into_iter()
                            .map(|e| (e.id, format!("{} {}", e.prenom, e.nom)))
                            .collect(),
                    );
                }
                Err(e) => {
                    ecriture.erreur.try_set(Some(e.to_string()));
                }
            }
        });
    };
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => {
                let clos = d.projet.clos;
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {d.inscrits.into_iter().map(|x| {
                            let eleve = x.eleve_id;
                            view! {
                                <li class="voy-ligne">
                                    <span>{x.eleve}</span>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().cdi_projet_desinscrire(id, eleve).await?;
                                            Ok("Élève désinscrit.".to_string())
                                        })
                                    })>"Désinscrire"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    {(!clos).then(|| view! {
                        <form class="dis-ligne" role="search" on:submit=chercher>
                            <ChampTexte id=format!("cdi-inscrire-{id}") libelle="Élève à inscrire" valeur=texte/>
                            <button type="submit" class="ui-btn ui-btn--secondaire">"Chercher"</button>
                        </form>
                        <ul class="voy-liste voy-liste--simple">
                            {move || resultats.get().into_iter().map(|(eleve, nom)| view! {
                                <li class="voy-ligne">
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        resultats.set(Vec::new());
                                        ecriture.lancer(async move {
                                            session::client().cdi_projet_inscrire(id, vec![eleve]).await?;
                                            Ok("Élève inscrit.".to_string())
                                        });
                                    })>{format!("Inscrire {nom}")}</Bouton>
                                </li>
                            }).collect_view()}
                        </ul>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cdi_clore_projet(id).await?;
                                Ok("Projet clos.".to_string())
                            })
                        })>"Clore le projet"</Bouton>
                    })}
                }.into_any()
            }
        }}
    }
}

fn statut_commande(s: &str) -> &'static str {
    match s {
        "panier" => "Panier",
        "commandee" => "Commandée",
        "recue_partiellement" => "Reçue en partie",
        "recue" => "Reçue",
        _ => "Annulée",
    }
}

fn euros(c: i64) -> String {
    format!("{},{:02} €", c / 100, c % 100)
}

#[component]
pub fn Commandes() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouverte = RwSignal::new(None::<Uuid>);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_commandes().await }
    });
    let fournisseur = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let creer = move |_| {
        let n = NouvelleCommandeDto {
            fournisseur: fournisseur.get_untracked(),
            libelle: libelle.get_untracked(),
        };
        ecriture.lancer(async move {
            let c = session::client().cdi_creer_commande(&n).await?;
            libelle.try_set(String::new());
            ouverte.try_set(Some(c.id));
            Ok("Panier créé.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <p class="texte-attenue">"Le suivi des commandes ne passe aucune écriture comptable."</p>
        <ChampTexte id="cdi-cmd-fournisseur" libelle="Fournisseur" valeur=fournisseur/>
        <ChampTexte id="cdi-cmd-libelle" libelle="Libellé" valeur=libelle/>
        <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Nouveau panier"</Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des commandes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune commande" message="Créez un panier pour préparer un achat."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|c| {
                        let id = c.id;
                        view! {
                            <li class="voy-ligne">
                                <p><strong>{c.libelle.clone()}</strong>{format!(" · {} · {} · {} ligne(s) · {}", c.fournisseur, statut_commande(&c.statut), c.lignes, euros(c.total_centimes))}</p>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    ouverte.update(|o| *o = if *o == Some(id) { None } else { Some(id) })
                                })>"Détail"</Bouton>
                                {move || (ouverte.get() == Some(id)).then(|| view! { <Detail id=id version=version ecriture=ecriture/> })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Detail(id: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let detail = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_commande(id).await }
    });
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => {
                let statut = d.commande.statut.clone();
                let panier = statut == "panier";
                let ouverte = statut == "commandee" || statut == "recue_partiellement";
                let annulable = panier || statut == "commandee";
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {d.lignes.into_iter().map(|l| view! { <Ligne l=l commande=id panier=panier ouverte=ouverte ecriture=ecriture/> }).collect_view()}
                    </ul>
                    {panier.then(|| view! {
                        <NouvelleLigne commande=id ecriture=ecriture/>
                        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cdi_envoyer_commande(id).await?;
                                Ok("Commande notée comme passée.".to_string())
                            })
                        })>"Commande passée"</Bouton>
                    })}
                    {annulable.then(|| view! {
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cdi_annuler_commande(id).await?;
                                Ok("Commande annulée.".to_string())
                            })
                        })>"Annuler la commande"</Bouton>
                    })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Ligne(
    l: LigneCommandeDto,
    commande: Uuid,
    panier: bool,
    ouverte: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = l.id;
    let reste = l.quantite - l.quantite_recue;
    let sans_notice = l.notice_id.is_none();
    let texte = format!(
        "{} · {} commandé(s), {} reçu(s){}",
        l.titre,
        l.quantite,
        l.quantite_recue,
        l.prix_unitaire_centimes
            .map(|p| format!(" · {} l'unité", euros(p)))
            .unwrap_or_default()
    );
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            {panier.then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().cdi_retirer_ligne(commande, id).await?;
                        Ok("Ligne retirée.".to_string())
                    })
                })>"Retirer"</Bouton>
            })}
            {(ouverte && reste > 0).then(|| view! { <Reception ligne=id reste=reste sans_notice=sans_notice ecriture=ecriture/> })}
        </li>
    }
}

#[component]
fn NouvelleLigne(commande: Uuid, ecriture: Ecriture) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let isbn = RwSignal::new(String::new());
    let quantite = RwSignal::new("1".to_string());
    let prix = RwSignal::new(String::new());
    let suggestion = RwSignal::new(String::new());
    let suggestions = LocalResource::new(|| async { session::client().cdi_suggestions().await });
    let ajouter = move |_| {
        let prix_unitaire_centimes = match prix_en_centimes(&prix.get_untracked()) {
            Ok(p) => p,
            Err(m) => {
                ecriture.erreur.set(Some(m));
                return;
            }
        };
        let Ok(q) = quantite.get_untracked().trim().parse::<i32>() else {
            ecriture
                .erreur
                .set(Some("Quantité : un nombre de 1 à 200.".into()));
            return;
        };
        let n = NouvelleLigneDto {
            titre: titre.get_untracked(),
            isbn: isbn.get_untracked(),
            quantite: q,
            prix_unitaire_centimes,
            notice_id: None,
            suggestion_id: Uuid::parse_str(&suggestion.get_untracked()).ok(),
        };
        ecriture.lancer(async move {
            session::client().cdi_ajouter_ligne(commande, &n).await?;
            for s in [titre, isbn, prix, suggestion] {
                s.try_set(String::new());
            }
            Ok("Ligne ajoutée.".to_string())
        });
    };
    view! {
        {move || suggestions.get().and_then(Result::ok).map(|l| {
            let retenues: Vec<(String, String)> = std::iter::once((String::new(), "Aucune".to_string()))
                .chain(l.into_iter().filter(|s| s.statut == "retenue").map(|s| (s.id.to_string(), s.titre)))
                .collect();
            view! { <Selection id=format!("cdi-ligne-sug-{commande}") libelle="Suggestion servie" valeur=suggestion options=retenues/> }
        })}
        <ChampTexte id=format!("cdi-ligne-titre-{commande}") libelle="Titre" valeur=titre/>
        <ChampTexte id=format!("cdi-ligne-isbn-{commande}") libelle="ISBN (facultatif)" valeur=isbn/>
        <ChampTexte id=format!("cdi-ligne-qte-{commande}") libelle="Quantité" valeur=quantite/>
        <ChampTexte id=format!("cdi-ligne-prix-{commande}") libelle="Prix unitaire en euros (facultatif)" valeur=prix/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter au panier"</Bouton>
    }
}

#[component]
fn Reception(ligne: Uuid, reste: i32, sans_notice: bool, ecriture: Ecriture) -> impl IntoView {
    let quantite = RwSignal::new(reste.to_string());
    let localisation = RwSignal::new(String::new());
    let notice = RwSignal::new(None::<(Uuid, String)>);
    let localisations =
        LocalResource::new(|| async { session::client().cdi_localisations().await });
    let recevoir = move |_| {
        let (Ok(q), Ok(localisation_id)) = (
            quantite.get_untracked().trim().parse::<i32>(),
            Uuid::parse_str(&localisation.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Indiquez la quantité et l'emplacement.".into()));
            return;
        };
        let r = ReceptionnerDto {
            quantite: q,
            localisation_id,
            notice_id: notice.get_untracked().map(|(i, _)| i),
        };
        ecriture.lancer(async move {
            let x = session::client().cdi_receptionner(ligne, &r).await?;
            Ok(format!(
                "Reçu. Codes-barres : {}",
                x.codes_barres.join(", ")
            ))
        });
    };
    view! {
        {sans_notice.then(|| view! {
            <p>"Choisissez la notice du catalogue (à créer d'abord si elle n'existe pas)."</p>
            <ChercherNotice id=format!("cdi-recu-q-{ligne}") on_choisi=Callback::new(move |n| notice.set(Some(n)))/>
            {move || notice.get().map(|(_, t)| view! { <p>{format!("Notice : {t}")}</p> })}
        })}
        <ChampTexte id=format!("cdi-recu-q-n-{ligne}") libelle="Quantité reçue" valeur=quantite/>
        {move || localisations.get().and_then(Result::ok).map(|l| {
            let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                .chain(l.into_iter().filter(|x| x.actif).map(|x| (x.id.to_string(), x.libelle)))
                .collect();
            view! { <Selection id=format!("cdi-recu-loc-{ligne}") libelle="Emplacement" valeur=localisation options=options/> }
        })}
        <Bouton variante=Variante::Secondaire on_click=Callback::new(recevoir)>"Réceptionner"</Bouton>
    }
}
