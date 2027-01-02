//! Prévision et production (socle 40, lot R3) : `/web/repas/prevision`. Le serveur calcule avec la même règle de
//! droit que le self ; l'écran affiche, fige, liste de secours, étiquettes, commande et repas servis.

use chrono::{Duration, NaiveDate, NaiveTime};
use ent_web_api::repas_exploitation::{EffectifDto, PrestataireDto};
use ent_web_api::restauration::ActiviteRepasDto;
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Statistique,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::self_r2::imprimer;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue, lire_heure};

/// Services actifs en options de liste.
pub(crate) fn options_services(l: &[ActiviteRepasDto]) -> Vec<(String, String)> {
    l.iter()
        .filter(|a| a.actif)
        .map(|a| (a.id.to_string(), a.libelle.clone()))
        .collect()
}

fn libelle_instant(i: &str) -> &'static str {
    match i {
        "j_moins_7" => "Une semaine avant",
        "j_moins_1" => "La veille",
        "j0" => "Le jour même",
        _ => "À la demande",
    }
}

#[component]
pub fn PagePrevisionRepas() -> impl IntoView {
    let moteur = use_droits_moteur();
    let services = LocalResource::new(|| async { session::client().activites_repas().await });
    view! {
        <Title text="Prévision des repas"/>
        <EnTetePage
            surtitre="Cantine".to_string()
            titre="Prévision des repas".to_string()
            sous_titre="Combien préparer, pour quel service, et ce qui a été prévu avant.".to_string()
        />
        {move || {
            let m = moteur.get();
            if !(m.peut_scanner_repas() || m.peut_gerer_repas()) {
                return view! {
                    <EtatVide titre="Écran réservé" message="La prévision est réservée à la restauration."/>
                }.into_any();
            }
            let gerer = m.peut_gerer_repas();
            match services.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des services…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| services.refetch())/>
                }.into_any(),
                Some(Ok(l)) => {
                    let options = options_services(&l);
                    if options.is_empty() {
                        view! { <EtatVide titre="Aucun service" message="Créez d'abord un service dans les réglages."/> }.into_any()
                    } else {
                        view! { <Prevision options=options gerer=gerer/> }.into_any()
                    }
                }
            }
        }}
    }
}

#[component]
fn Prevision(options: Vec<(String, String)>, gerer: bool) -> impl IntoView {
    let service = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let jour = RwSignal::new(String::new());
    // La date est posée après l'hydratation : le prochain jour de service (à défaut, demain).
    Effect::new(move |_| {
        let Ok(activite) = service.get_untracked().parse::<Uuid>() else {
            return;
        };
        leptos::task::spawn_local(async move {
            let j = session::client()
                .repas_prochain_jour(activite)
                .await
                .unwrap_or_else(|_| aujourdhui() + Duration::days(1));
            if jour.get_untracked().is_empty() {
                jour.set(j.to_string());
            }
        });
    });
    let choix = Memo::new(move |_| {
        Some((
            service.get().parse::<Uuid>().ok()?,
            jour.get().parse::<NaiveDate>().ok()?,
        ))
    });
    view! {
        <section class="classe-section">
            <Selection id="prev-service" libelle="Service" valeur=service options=options/>
            <ChampTexte id="prev-jour" libelle="Jour" genre="date" valeur=jour/>
        </section>
        {move || choix.get().map(|(activite, j)| view! { <Jour activite=activite jour=j gerer=gerer/> })}
        {gerer.then(|| view! {
            {move || choix.get().map(|(activite, j)| view! { <super::choix_r4::ChoixCuisine activite=activite jour=j/> })}
            <super::choix_r4::Pannes/>
            <Prestataire/> <Historique/>
        })}
    }
}

#[component]
fn Jour(activite: Uuid, jour: NaiveDate, gerer: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let effectif = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().repas_effectif(activite, jour).await }
    });
    let servis = RwSignal::new(String::new());
    let detail = RwSignal::new(None::<&'static str>);
    view! {
        <section class="classe-section">
            <h2>{date_longue(jour)}</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match effectif.get() {
                None => view! { <Squelette lignes=4 libelle="Calcul de la prévision…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| effectif.refetch())/>
                }.into_any(),
                Some(Ok(e)) => vue_effectif(e).into_any(),
            }}
            <ChampTexte id="prev-servis" libelle="Repas servis (comptage de fin de service)" valeur=servis/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let Ok(n) = servis.get_untracked().trim().parse::<i32>() else {
                    ecriture.erreur.set(Some("Saisissez un nombre de repas.".to_string()));
                    return;
                };
                ecriture.lancer(async move {
                    session::client().repas_servis_poser(activite, jour, n).await?;
                    Ok("Comptage enregistré.".to_string())
                })
            })>"Enregistrer le comptage"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| detail.set(Some("secours")))>
                "Liste de secours"
            </Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| detail.set(Some("assiettes")))>
                "Assiettes adaptées et étiquettes"
            </Bouton>
            {gerer.then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        let f = session::client().repas_figer(activite, jour).await?;
                        Ok(if f.nouveau { "Prévision figée." } else { "Cet instantané existe déjà." }.to_string())
                    }))>"Figer la prévision"</Bouton>
            })}
        </section>
        {move || detail.get().map(|d| if d == "secours" {
            view! { <Secours activite=activite jour=jour/> }.into_any()
        } else {
            view! { <Assiettes activite=activite jour=jour/> }.into_any()
        })}
        {gerer.then(|| view! { <Commandes activite=activite jour=jour/> })}
    }
}

fn vue_effectif(e: EffectifDto) -> impl IntoView {
    let stat = |libelle: &str, n: u32| {
        let t = n.to_string();
        view! { <Statistique libelle=libelle.to_string() valeur=Signal::derive(move || t.clone())/> }
    };
    view! {
        <div class="ui-grille-stats">
            {stat("À préparer", e.total)}
            {stat("Forfait", e.forfait)}
            {stat("Réservés", e.reserves)}
            {stat("Retirés", e.retires)}
            {stat("Paniers des familles", e.paniers_famille)}
            {stat("En sortie", e.en_sortie)}
            {stat("Attendus et passés", e.pris)}
            {stat("Attendus non passés", e.manquants)}
            {stat("Imprévus", e.imprevus)}
        </div>
        {e.taux_presence_pct.zip(e.effectif_suggere).map(|(t, s)| view! {
            <p>{format!("Taux de présence observé : {t} %. Au même taux, {s} repas. La prévision n'est pas corrigée d'office.")}</p>
        })}
        {e.ecart_depuis_la_veille.filter(|x| *x != 0).map(|x| view! {
            <Alerte niveau=Niveau::Avertissement titre=format!("L'effectif a changé de {x:+} depuis la veille.")/>
        })}
        {e.servis.map(|s| view! { <p>{format!("Repas servis comptés : {s}")}</p> })}
        <h3>"Par plat"</h3>
        {if e.plats.is_empty() {
            view! { <p class="texte-attenue">"Aucun menu publié ce jour-là."</p> }.into_any()
        } else {
            view! {
                <ul class="ui-liste">
                    {e.plats.into_iter().map(|p| view! {
                        <li class="ui-liste__element"><div class="ui-liste__principal">
                            <span class="ui-liste__titre">{p.libelle}</span>
                            <span class="ui-liste__detail">{format!("{} portion{}", p.nombre, if p.nombre > 1 { "s" } else { "" })}</span>
                        </div></li>
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        <ul>
            {e.instantanes.into_iter().map(|i| view! {
                <li>{format!("{} : {} repas (figé le {})", libelle_instant(&i.instant), i.total, date_heure_paris(i.cree_le))}</li>
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Secours(activite: Uuid, jour: NaiveDate) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().repas_secours(activite, jour).await },
        );
    view! {
        <section class="classe-section">
            <h3>{format!("Liste de secours — {}", date_longue(jour))}</h3>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| imprimer())>"Imprimer"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ol>
                        {l.into_iter().map(|x| view! {
                            <li>{format!("{} {} — {}", x.nom.to_uppercase(), x.prenom, x.classe.unwrap_or_default())}</li>
                        }).collect_view()}
                    </ol>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Assiettes(activite: Uuid, jour: NaiveDate) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        session::client().repas_assiettes(activite, jour).await
    });
    view! {
        <section class="classe-section">
            <h3>"Assiettes adaptées"</h3>
            <p class="texte-attenue">"Consignes en vigueur aujourd'hui. La consultation est enregistrée."</p>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
                }.into_any(),
                Some(Ok(a)) if !a.sante_active => view! {
                    <Alerte niveau=Niveau::Info titre="Consignes non gérées dans ScolIA : la liste de l'infirmerie fait foi."/>
                }.into_any(),
                Some(Ok(a)) => view! {
                    <ul>{a.par_consigne.into_iter().map(|(c, n)| view! { <li>{format!("{c} : {n}")}</li> }).collect_view()}</ul>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| imprimer())>"Imprimer les étiquettes"</Bouton>
                    <div class="ui-grille-stats">
                        {a.etiquettes.into_iter().map(|x| view! {
                            <div class="ui-carte">
                                <p><strong>{format!("{} {}", x.prenom, x.nom.to_uppercase())}</strong></p>
                                <p>{x.classe.unwrap_or_default()}</p>
                                <p>{x.consignes.join(", ")}</p>
                            </div>
                        }).collect_view()}
                    </div>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Commandes(activite: Uuid, jour: NaiveDate) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().repas_commandes_prestataire(jour).await }
    });
    view! {
        <section class="classe-section">
            <h3>"Commande au prestataire"</h3>
            <p class="texte-attenue">"ScolIA prépare le texte, sans aucun nom. Envoyez-le, puis marquez-le transmis."</p>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().repas_commande_preparer(activite, jour).await?;
                    Ok("Commande préparée.".to_string())
                }))>"Préparer la commande"</Bouton>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    {l.into_iter().map(|c| {
                        let id = c.id;
                        view! {
                            <div class="ui-carte">
                                <pre>{c.texte}</pre>
                                {match c.transmise_le {
                                    Some(d) => view! { <p>{format!("Transmise le {}", date_heure_paris(d))}</p> }.into_any(),
                                    None => view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().repas_commande_transmise(id).await?;
                                                Ok("Commande marquée transmise.".to_string())
                                            })
                                        })>"Marquer transmise"</Bouton>
                                    }.into_any(),
                                }}
                            </div>
                        }
                    }).collect_view()}
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Prestataire() -> impl IntoView {
    let lu = LocalResource::new(|| async { session::client().repas_prestataire().await });
    view! {
        <section class="classe-section">
            <h2>"Prestataire de restauration"</h2>
            {move || match lu.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
                }.into_any(),
                Some(Ok(p)) => view! { <FormPrestataire initial=p/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormPrestataire(initial: Option<PrestataireDto>) -> impl IntoView {
    let p = initial;
    let nom = RwSignal::new(
        p.as_ref()
            .map(|p| p.raison_sociale.clone())
            .unwrap_or_default(),
    );
    let courriel = RwSignal::new(
        p.as_ref()
            .map(|p| p.courriel_commande.clone())
            .unwrap_or_default(),
    );
    let heure = RwSignal::new(
        p.as_ref()
            .and_then(|p| p.heure_commande)
            .map(|h| h.format("%H:%M").to_string())
            .unwrap_or_default(),
    );
    let contrat = RwSignal::new(
        p.as_ref()
            .and_then(|p| p.contrat_sous_traitance_le)
            .map(|d| d.to_string())
            .unwrap_or_default(),
    );
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    view! {
        <ChampTexte id="presta-nom" libelle="Raison sociale" valeur=nom/>
        <ChampTexte id="presta-courriel" libelle="Adresse de commande" genre="email" valeur=courriel/>
        <ChampTexte id="presta-heure" libelle="Heure limite de commande" genre="time" valeur=heure/>
        <ChampTexte id="presta-contrat" libelle="Contrat de sous-traitance des données signé le" genre="date" valeur=contrat/>
        <RetourEcriture ecriture=ecriture/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
            let heure_lue: Option<NaiveTime> = lire_heure(&heure.get_untracked());
            let corps = PrestataireDto {
                raison_sociale: nom.get_untracked(),
                courriel_commande: courriel.get_untracked(),
                heure_commande: heure_lue,
                contrat_sous_traitance_le: contrat.get_untracked().parse().ok(),
            };
            ecriture.lancer(async move {
                session::client().repas_prestataire_poser(&corps).await?;
                Ok("Prestataire enregistré.".to_string())
            })
        })>"Enregistrer le prestataire"</Bouton>
    }
}

#[component]
fn Historique() -> impl IntoView {
    let historique = LocalResource::new(|| async {
        let fin = aujourdhui();
        session::client()
            .repas_prevu_servi(fin - Duration::days(30), fin)
            .await
    });
    view! {
        <section class="classe-section">
            <h2>"Prévu et servi, trente derniers jours"</h2>
            {move || match historique.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| historique.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun comptage de fin de service."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|h| view! {
                            <li>{format!("{} : {} prévus, {} servis", date_longue(h.jour),
                                h.prevu.map(|p| p.to_string()).unwrap_or_else(|| "—".to_string()), h.servis)}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
