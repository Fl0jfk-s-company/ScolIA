//! `/web/direction/accueils` : l'accueil proposé à chaque profil (P10), les liens de l'établissement, les postes
//! partagés, et la mesure d'audience (P13). Tout marche sans rien régler : la page ne sert qu'à adapter.

use ent_types::portail_perso::*;
use ent_web_api::types_portail::PortailAujourdhui;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::nombre_audience;
use super::OrdreTuiles;
use crate::modules::accueil::TuilesEnLecture;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::portail::use_portail;
use crate::noyau::session;

fn profils() -> Vec<(String, String)> {
    PROFILS
        .iter()
        .map(|(_, c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

#[component]
pub fn PageGestionAccueils() -> impl IntoView {
    let moteur = use_droits_moteur();
    let modeles = Memo::new(move |_| moteur.get().a_etablissement("portail.modeles.gerer"));
    let liens = Memo::new(move |_| moteur.get().a_etablissement("portail.liens.gerer"));
    view! {
        <Title text="Accueils des utilisateurs"/>
        <EnTetePage
            surtitre="Administration".to_string()
            titre="Accueils des utilisateurs".to_string()
            sous_titre="ScolIA propose déjà un accueil à chaque profil. Changez-le seulement si vous en avez besoin.".to_string()
        />
        {move || modeles.get().then(|| view! { <Modeles/> })}
        {move || liens.get().then(|| view! { <Liens/> })}
        {move || modeles.get().then(|| view! { <Postes/><ReglagesGeneraux/><AudienceVue/><Journal/> })}
        {move || (moteur.get().charge() && !modeles.get() && !liens.get()).then(|| view! { <AccesRefuse/> })}
    }
}

// ── Ordre des tuiles et raccourcis par profil ────────────────────────────────────────────────────────────────────────

#[component]
fn Modeles() -> impl IntoView {
    let profil = RwSignal::new("famille".to_string());
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        let p = profil.get();
        async move { session::client().portail_modele(&p).await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        <section class="mac-section" aria-labelledby="ges-modeles">
            <h2 id="ges-modeles">"Accueil par profil"</h2>
            <Selection id="ges-profil" libelle="Profil" valeur=profil options=profils()/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=5 libelle="Chargement de l'accueil…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(m)) => view! { <EditeurModele modele=m recharger=recharger/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn EditeurModele(modele: ModelePortail, recharger: Callback<()>) -> impl IntoView {
    let code = code_profil(modele.profil);
    let tuiles = RwSignal::new(modele.tuiles);
    let personnalise = modele.personnalise;
    // Six lignes fixes : on remplit celles que l'on veut, une ligne vide est ignorée.
    let mut raccourcis: Vec<(RwSignal<String>, RwSignal<String>)> = modele
        .raccourcis
        .into_iter()
        .map(|r| (RwSignal::new(r.libelle), RwSignal::new(r.chemin)))
        .collect();
    while raccourcis.len() < MAX_RACCOURCIS {
        raccourcis.push((RwSignal::new(String::new()), RwSignal::new(String::new())));
    }
    let raccourcis = StoredValue::new(raccourcis);
    let ecriture = Ecriture::nouveau(recharger);
    let envoyer = move |defaut: bool| {
        let b = EnregistrerModele {
            ordre: if defaut {
                Vec::new()
            } else {
                tuiles.with_untracked(|l| l.iter().map(|t| t.code.clone()).collect())
            },
            raccourcis: raccourcis
                .get_value()
                .iter()
                .map(|(l, c)| RaccourciPortail {
                    libelle: l.get_untracked().trim().to_string(),
                    chemin: c.get_untracked().trim().to_string(),
                })
                .filter(|r| !r.libelle.is_empty() || !r.chemin.is_empty())
                .collect(),
        };
        ecriture.lancer(async move {
            session::client()
                .portail_modele_enregistrer(code, &b)
                .await?;
            Ok("Accueil enregistré pour ce profil.".to_string())
        });
    };
    let apercu = RwSignal::new(None::<PortailAujourdhui>);
    let voir = Ecriture::nouveau(Callback::new(|_| ()));
    view! {
        <p class="texte-attenue">
            "Chacun peut ensuite ranger son accueil à sa façon. Une alerte, une fermeture ou un cours changé passent toujours devant."
        </p>
        <OrdreTuiles tuiles=tuiles masquer=false/>
        <details class="mac-details">
            <summary>"Raccourcis vers des écrans de l'ENT"</summary>
            <p class="texte-attenue">"Copiez l'adresse de l'écran, par exemple /web/restauration. Chacun ne voit que les écrans auxquels il a droit."</p>
            {raccourcis.get_value().into_iter().enumerate().map(|(i, (l, c))| view! {
                <div class="mac-paire">
                    <ChampTexte id=format!("ges-rac-l{i}") libelle=format!("Raccourci {} : texte", i + 1) valeur=l/>
                    <ChampTexte id=format!("ges-rac-c{i}") libelle=format!("Raccourci {} : adresse", i + 1) valeur=c placeholder="/web/…"/>
                </div>
            }).collect_view()}
        </details>
        <RetourEcriture ecriture=ecriture/>
        <RetourEcriture ecriture=voir/>
        <p class="mac-liens">
            <Bouton en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(move |_| envoyer(false))>"Enregistrer"</Bouton>
            {personnalise.then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| envoyer(true))>"Revenir à l'ordre de ScolIA"</Bouton>
            })}
            <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || voir.en_cours.get())
                on_click=Callback::new(move |_| voir.lancer(async move {
                    let p = session::client().portail_voir_comme(code).await?;
                    apercu.set(Some(p));
                    Ok("Aperçu affiché.".to_string())
                }))>"Voir comme ce profil"</Bouton>
        </p>
        {move || apercu.get().map(|p| view! {
            <div class="mac-apercu">
                <Alerte niveau=Niveau::Info titre="Aperçu avec des données inventées.">
                    <p>"Aucun élève ni aucune famille de l'établissement n'apparaît ici."</p>
                </Alerte>
                <TuilesEnLecture page=p/>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| apercu.set(None))>"Fermer l'aperçu"</Bouton>
            </div>
        })}
    }
}

// ── Liens de l'établissement ─────────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct LienSaisi {
    libelle: RwSignal<String>,
    url: RwSignal<String>,
    /// Vide : tout le monde.
    profil: RwSignal<String>,
}

#[component]
fn Liens() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().portail_liens().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        <section class="mac-section" aria-labelledby="ges-liens">
            <h2 id="ges-liens">"Liens de l'établissement"</h2>
            <p class="texte-attenue">"Site de l'établissement, manuels numériques, transport scolaire… Ils s'affichent sur l'accueil."</p>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des liens…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(l)) => view! { <EditeurLiens liens=l recharger=recharger/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn EditeurLiens(liens: LiensEtablissement, recharger: Callback<()>) -> impl IntoView {
    // Un lien réservé à plusieurs profils garde cette liste tant qu'on ne choisit pas autre chose.
    let plusieurs = |p: &[ent_web_api::types_portail::ProfilPortail]| {
        p.iter()
            .map(|x| code_profil(*x))
            .collect::<Vec<_>>()
            .join(",")
    };
    let nouveau = |l: String, u: String, p: String| LienSaisi {
        libelle: RwSignal::new(l),
        url: RwSignal::new(u),
        profil: RwSignal::new(p),
    };
    let lignes = RwSignal::new(
        liens
            .liens
            .into_iter()
            .map(|l| nouveau(l.libelle, l.url, plusieurs(&l.profils)))
            .collect::<Vec<_>>(),
    );
    let ecriture = Ecriture::nouveau(recharger);
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = LiensEtablissement {
            liens: lignes.with_untracked(|l| {
                l.iter()
                    .map(|x| LienEtablissement {
                        libelle: x.libelle.get_untracked().trim().to_string(),
                        url: x.url.get_untracked().trim().to_string(),
                        profils: x
                            .profil
                            .get_untracked()
                            .split(',')
                            .filter_map(profil_de_code)
                            .collect(),
                    })
                    .filter(|x| !x.libelle.is_empty() || !x.url.is_empty())
                    .collect()
            }),
        };
        ecriture.lancer(async move {
            session::client().portail_liens_enregistrer(&b).await?;
            Ok("Liens enregistrés.".to_string())
        });
    };
    view! {
        <form on:submit=enregistrer novalidate>
            {move || lignes.get().into_iter().enumerate().map(|(i, l)| {
                let mut options = vec![(String::new(), "Tout le monde".to_string())];
                options.extend(profils());
                let actuel = l.profil.get_untracked();
                if actuel.contains(',') {
                    let noms = actuel.split(',').filter_map(profil_de_code).map(libelle_profil).collect::<Vec<_>>().join(", ");
                    options.push((actuel, noms));
                }
                view! {
                    <div class="mac-paire">
                        <ChampTexte id=format!("ges-lien-l{i}") libelle=format!("Lien {} : texte", i + 1) valeur=l.libelle/>
                        <ChampTexte id=format!("ges-lien-u{i}") libelle=format!("Lien {} : adresse", i + 1) valeur=l.url genre="url" placeholder="https://…"/>
                        <Selection id=format!("ges-lien-p{i}") libelle=format!("Lien {} : visible par", i + 1) valeur=l.profil options=options/>
                        <Bouton taille=Taille::Compacte variante=Variante::Discret libelle_accessible=format!("Retirer le lien {}", i + 1)
                            on_click=Callback::new(move |_| lignes.update(|v| { v.remove(i); }))>"Retirer"</Bouton>
                    </div>
                }
            }).collect_view()}
            <RetourEcriture ecriture=ecriture/>
            <p class="mac-liens">
                {move || (lignes.with(Vec::len) < MAX_LIENS).then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lignes.update(|v| v.push(nouveau(String::new(), String::new(), String::new()))))>
                        "Ajouter un lien"
                    </Bouton>
                })}
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer les liens"</Bouton>
            </p>
        </form>
    }
}

// ── Postes partagés ──────────────────────────────────────────────────────────────────────────────────────────────────

#[component]
fn Postes() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().portail_postes().await }
    });
    let portail = use_portail();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        if let Some(p) = portail {
            p.rafraichir();
        }
    }));
    let libelle = RwSignal::new(String::new());
    let minutes = RwSignal::new("10".to_string());
    let declarer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = CreerPostePartage {
            libelle: libelle.get_untracked().trim().to_string(),
            inactivite_minutes: minutes.get_untracked().parse().unwrap_or(10),
        };
        ecriture.lancer(async move {
            session::client().portail_poste_declarer(&b).await?;
            libelle.set(String::new());
            Ok("Cet ordinateur est maintenant un poste partagé.".to_string())
        });
    };
    let delais: Vec<(String, String)> = [5, 10, 15, 30]
        .iter()
        .map(|m| (m.to_string(), format!("{m} minutes sans geste")))
        .collect();
    view! {
        <section class="mac-section" aria-labelledby="ges-postes">
            <h2 id="ges-postes">"Postes partagés"</h2>
            <p class="texte-attenue">
                "Salle des professeurs, loge, CDI : l'accueil n'y montre que des nombres, et la session se ferme seule quand personne ne touche l'écran. Faites cette déclaration depuis l'ordinateur concerné."
            </p>
            <form class="mac-formulaire mac-formulaire--ligne" on:submit=declarer novalidate>
                <ChampTexte id="ges-poste" libelle="Nom de cet ordinateur" valeur=libelle placeholder="Salle des professeurs, poste 2"/>
                <Selection id="ges-poste-min" libelle="Fermer après" valeur=minutes
                    options=delais/>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Déclarer cet ordinateur"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des postes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun poste partagé."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|p| {
                            let id = p.id;
                            let detail = format!("Fermeture après {} minutes · déclaré le {}", p.inactivite_minutes, p.cree_le.format("%d/%m/%Y"));
                            let retirer = format!("Retirer {}", p.libelle);
                            view! {
                                <li class="ui-liste__element">
                                    <span class="ui-liste__principal">
                                        <span class="ui-liste__titre">{p.libelle}</span>
                                        <span class="ui-liste__detail">{detail}</span>
                                    </span>
                                    <Bouton taille=Taille::Compacte variante=Variante::Discret libelle_accessible=retirer
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().portail_poste_retirer(id).await?;
                                            Ok("Poste retiré.".to_string())
                                        }))>"Retirer"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

// ── Réglages généraux, audience, journal ─────────────────────────────────────────────────────────────────────────────

#[component]
fn ReglagesGeneraux() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().portail_reglages().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="mac-section" aria-labelledby="ges-regl">
            <h2 id="ges-regl">"Réglages"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(r)) => {
                    let mesure = RwSignal::new(r.mesure_active);
                    let familles = RwSignal::new(r.alerte_familles);
                    view! {
                        <Case id="ges-alerte" libelle="Pendant une alerte réelle, montrer la consigne officielle aux familles et aux élèves" coche=familles/>
                        <Case id="ges-mesure" libelle="Compter les ouvertures d'écran, sans savoir qui" coche=mesure/>
                        <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| {
                                let b = ReglagePortailEtab { mesure_active: mesure.get_untracked(), alerte_familles: familles.get_untracked() };
                                ecriture.lancer(async move {
                                    session::client().portail_reglages_enregistrer(&b).await?;
                                    Ok("Réglages enregistrés.".to_string())
                                });
                            })>"Enregistrer les réglages"</Bouton>
                    }.into_any()
                }
            }}
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn AudienceVue() -> impl IntoView {
    let jours = RwSignal::new("30".to_string());
    let donnees = LocalResource::new(move || {
        let j = jours.get().parse::<i64>().unwrap_or(30);
        async move { session::client().portail_audience(j).await }
    });
    view! {
        <section class="mac-section" aria-labelledby="ges-aud">
            <h2 id="ges-aud">"Fréquentation"</h2>
            <p class="texte-attenue">"Des nombres d'ouvertures seulement : personne n'est suivi, aucun outil extérieur n'est utilisé."</p>
            <Selection id="ges-aud-j" libelle="Période" valeur=jours options=vec![
                ("7".into(), "7 derniers jours".into()),
                ("30".into(), "30 derniers jours".into()),
                ("365".into(), "12 derniers mois".into()),
            ]/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la fréquentation…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(a)) if !a.active => view! { <p class="texte-attenue">"Le comptage est désactivé."</p> }.into_any(),
                Some(Ok(a)) if a.par_ecran.is_empty() => view! { <EtatVide titre="Aucune mesure" message="Les premiers nombres apparaîtront avec l'usage."/> }.into_any(),
                Some(Ok(a)) => view! {
                    <div class="mac-audience">
                        {tableau("Par profil", a.par_profil)}
                        {tableau("Par écran", a.par_ecran)}
                        {tableau("Par support", a.par_support)}
                    </div>
                }.into_any(),
            }}
        </section>
    }
}

fn tableau(titre: &'static str, lignes: Vec<LigneAudience>) -> impl IntoView {
    view! {
        <table class="ui-tableau">
            <caption>{titre}</caption>
            <thead><tr><th scope="col">"Quoi"</th><th scope="col">"Ouvertures"</th></tr></thead>
            <tbody>
                {lignes.into_iter().map(|l| view! { <tr><th scope="row">{l.libelle}</th><td>{nombre_audience(l.nombre)}</td></tr> }).collect_view()}
            </tbody>
        </table>
    }
}

#[component]
fn Journal() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().portail_journal().await });
    view! {
        <details class="mac-details">
            <summary>"Qui a changé quoi"</summary>
            {move || match donnees.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|j| view! {
                            <li class="ui-liste__element">
                                <span class="mac-rappel__corps">
                                    <span>{j.resume}</span>
                                    <span class="ui-liste__detail">{format!("{} · {}", j.le.format("%d/%m/%Y"), j.par)}</span>
                                </span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                _ => view! { <p class="texte-attenue">"Aucun changement pour le moment."</p> }.into_any(),
            }}
        </details>
    }
}
