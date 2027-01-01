//! Écran du pilotage : période, catalogue des indicateurs, valeurs avec comparaison à l'an dernier, tableau de bord du profil.

use ent_types::pilotage::{IndicateurDto, OuvrirPeriodeBody, RecalculerBody};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, OptionSegment, Segmente,
    Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::concordance::Concordance;
use super::contexte::Contexte;
use super::documents::{Enquetes, Rapports};
use super::modele::*;
use super::publication::Publier;
use super::reglages::Reglages;
use super::suivi::{Objectifs, Vigies};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation::entrees_avec_moteur;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PagePilotage() -> impl IntoView {
    let moteur = use_droits_moteur();
    let catalogue = LocalResource::new(|| async { session::client().pil_indicateurs().await });
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    let nature = RwSignal::new("annee".to_string());
    let jour = RwSignal::new(String::new());
    let annee_choisie = RwSignal::new(String::new());
    let periode = RwSignal::new(None::<(Uuid, String)>);
    let code = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let version_tableau = RwSignal::new(0u32);
    let discret = RwSignal::new(false);
    // Tenu ici : le tableau se reconstruit quand le catalogue se relit, le profil choisi doit rester.
    let profil = RwSignal::new("direction".to_string());
    let apres_reglage = Callback::new(move |_| {
        catalogue.refetch();
        version_tableau.update(|v| *v += 1);
    });
    // Le jour du navigateur n'entre jamais dans le HTML du serveur : posé après l'hydratation.
    Effect::new(move |_| {
        if jour.get_untracked().is_empty() {
            jour.set(aujourdhui().format("%Y-%m-%d").to_string());
        }
    });
    let ouvrir = move |_| {
        let Some(Ok(l)) = annees.get_untracked() else {
            erreur.set(Some(
                "Les années scolaires ne sont pas encore chargées.".into(),
            ));
            return;
        };
        let voulue = annee_choisie.get_untracked();
        let Some(a) = l
            .iter()
            .find(|a| a.id.to_string() == voulue)
            .or_else(|| l.iter().find(|a| a.courante))
            .cloned()
        else {
            erreur.set(Some("Aucune année scolaire n'est disponible.".into()));
            return;
        };
        let Ok(j) = chrono::NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d") else {
            erreur.set(Some("La date n'est pas valide.".into()));
            return;
        };
        let n = nature.get_untracked();
        if n != "annee" && !jour_dans_annee(j, a.date_debut, a.date_fin) {
            erreur.set(Some(
                "Cette date n'est pas dans l'année scolaire choisie.".into(),
            ));
            return;
        }
        match bornes_periode(&n, a.date_debut, a.date_fin, j) {
            Err(m) => erreur.set(Some(m)),
            Ok((debut, fin)) => {
                erreur.set(None);
                let libelle = match n.as_str() {
                    "annee" => format!("Année {}", a.libelle),
                    "mois" => format!(
                        "Mois du {} au {}",
                        debut.format("%d/%m/%Y"),
                        fin.format("%d/%m/%Y")
                    ),
                    _ => format!("Jour {}", debut.format("%d/%m/%Y")),
                };
                ecriture.lancer(async move {
                    let p = session::client()
                        .pil_ouvrir_periode(&OuvrirPeriodeBody {
                            annee_id: a.id,
                            nature: n,
                            debut,
                            fin,
                        })
                        .await?;
                    periode.set(Some((p.id, libelle)));
                    Ok("Période prête.".to_string())
                });
            }
        }
    };
    view! {
        <Title text="Pilotage"/>
        <EnTetePage
            surtitre="Établissement".to_string()
            titre="Pilotage".to_string()
            sous_titre="Des chiffres agrégés, jamais des personnes. Une valeur calculée sur trop peu d'élèves n'est pas diffusée : elle apparaît masquée (—), jamais à zéro.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <Case id="pil-discret" libelle="Mode discret : cacher les chiffres à l'écran" coche=discret/>
        <AbonnementResume/>
        <section aria-labelledby="pil-periode">
            <h2 id="pil-periode" class="vs-section-titre">"Période"</h2>
            {move || match annees.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des années…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = l.iter().map(|a| (a.id.to_string(), format!("{}{}", a.libelle, if a.courante { " (courante)" } else { "" }))).collect();
                    if annee_choisie.get_untracked().is_empty() {
                        if let Some(c) = l.iter().find(|a| a.courante) {
                            annee_choisie.set(c.id.to_string());
                        }
                    }
                    view! { <Selection id="pil-annee" libelle="Année scolaire" valeur=annee_choisie options=options/> }.into_any()
                }
            }}
            <Segmente
                nom="pil-nature"
                legende="Nature de la période"
                options=NATURES.iter().map(|(v, l)| OptionSegment::new(*v, *l)).collect()
                valeur=nature
            />
            {move || (nature.get() != "annee").then(|| view! {
                <ChampTexte id="pil-jour" libelle="Jour ou mois voulu" genre="date" valeur=jour/>
            })}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(ouvrir)>"Afficher cette période"</Bouton>
            {move || periode.get().map(|(_, l)| view! { <p>"Période affichée : " <strong>{l}</strong></p> })}
        </section>
        <section aria-labelledby="pil-catalogue">
            <h2 id="pil-catalogue" class="vs-section-titre">"Indicateurs"</h2>
            {move || match catalogue.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du catalogue…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| catalogue.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <Catalogue indicateurs=l code=code version=version_tableau/> }.into_any(),
            }}
        </section>
        {move || match (code.get(), periode.get(), catalogue.get()) {
            (Some(c), Some((p, _)), Some(Ok(cat))) => {
                let unite = unite_de(&cat, &c).to_string();
                let unite_serie = unite.clone();
                let libelle = cat.iter().find(|i| i.code == c).map(|i| libelle_affiche(&i.libelle)).unwrap_or_else(|| c.clone());
                let peut_recalculer = moteur.get().a_etablissement("pilotage.parametrer") && est_calcule(&c);
                Some(view! {
                    <Valeurs code=c.clone() periode=p unite=unite libelle=libelle peut_recalculer=peut_recalculer discret=discret version=version_tableau/>
                    <Evolution code=c.clone() periode=p unite=unite_serie discret=discret/>
                <Contexte code=c periode=p/>
                }.into_any())
            }
            (Some(_), None, _) => Some(view! { <Alerte niveau=Niveau::Info titre="Choisissez d'abord une période."/> }.into_any()),
            _ => None,
        }}
        {move || match (periode.get(), catalogue.get()) {
            (Some((p, _)), Some(Ok(cat))) => Some(view! { <TableauDeBord periode=p catalogue=cat version=version_tableau discret=discret profil=profil/> }),
            _ => None,
        }}
        {move || match (periode.get(), catalogue.get()) {
            (Some((p, _)), Some(Ok(cat))) => Some(view! {
                <Vigies periode=p catalogue=cat.clone()/>
                <Objectifs periode=p catalogue=cat/>
            }),
            _ => None,
        }}
        {move || match periode.get() {
            Some((p, _)) if moteur.get().a_etablissement("pilotage.rapports.lire") => Some(view! { <Rapports periode=p/> }),
            _ => None,
        }}
        {move || match periode.get() {
            Some((p, _)) if moteur.get().a_etablissement("pilotage.publier") => Some(view! { <Publier periode=p/> }),
            _ => None,
        }}
        {move || match periode.get() {
            Some((p, _)) if moteur.get().a_etablissement("pilotage.enquetes.lire") => Some(view! { <Enquetes periode=p/> }),
            _ => None,
        }}
        {move || match periode.get() {
            Some((p, _)) if moteur.get().a_etablissement("pilotage.concordance") => Some(view! { <Concordance periode=p/> }),
            _ => None,
        }}
        {move || moteur.get().a_etablissement("suivi.statistiques.lire").then(|| view! { <crate::modules::suivi_protection::StatistiquesSuivi/> })}
        {move || moteur.get().a_etablissement("pilotage.parametrer").then(|| view! { <Reglages apres=apres_reglage/> })}
    }
}

#[component]
fn Catalogue(
    indicateurs: Vec<IndicateurDto>,
    code: RwSignal<Option<String>>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let groupes = groupes_catalogue(&indicateurs);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {groupes.into_iter().map(|(nom, liste)| view! {
            <div class="pil-groupe">
                <h3>{nom}</h3>
                <ul class="voy-liste voy-liste--simple">
                    {liste.into_iter().map(|i| {
                        let calcule = est_calcule(&i.code);
                        let c = i.code.clone();
                        let c_epingle = i.code.clone();
                        view! {
                            <li class="pil-indicateur">
                                <span>{libelle_affiche(&i.libelle)}</span>
                                {if calcule {
                                    view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| code.set(Some(c.clone())))>"Voir les valeurs"</Bouton> }.into_any()
                                } else {
                                    view! { <Badge libelle="Pas encore calculé"/> }.into_any()
                                }}
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                    let c = c_epingle.clone();
                                    ecriture.lancer(async move {
                                        session::client().pil_epingler(&c).await?;
                                        Ok("Ajouté à mon tableau.".to_string())
                                    });
                                })>"Épingler"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </div>
        }).collect_view()}
    }
}

#[component]
fn Valeurs(
    code: String,
    periode: Uuid,
    unite: String,
    libelle: String,
    peut_recalculer: bool,
    discret: RwSignal<bool>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let peut_retirer = moteur
        .get_untracked()
        .a_etablissement("pilotage.concordance");
    let code_externe = StoredValue::new(code.clone());
    let c2 = code.clone();
    let comparaison = LocalResource::new(move || {
        let c = c2.clone();
        async move { session::client().pil_comparaison(&c, periode).await }
    });
    let code_rc = code.clone();
    // Les tuiles du tableau se relisent aussi après un recalcul.
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        comparaison.refetch();
        version.update(|v| *v += 1);
    }));
    view! {
        <section aria-labelledby="pil-valeurs">
            <h2 id="pil-valeurs" class="vs-section-titre">{libelle}</h2>
            <RetourEcriture ecriture=ecriture/>
            {peut_recalculer.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let c = code_rc.clone();
                    ecriture.lancer(async move {
                        session::client().pil_recalculer(&RecalculerBody { code: c, periode_id: periode }).await?;
                        Ok("Valeurs recalculées.".to_string())
                    });
                })>"Recalculer maintenant"</Bouton>
            })}
            {move || match comparaison.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des valeurs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comparaison.refetch())/> }.into_any(),
                Some(Ok(c)) if c.actuelle.is_empty() => view! {
                    <EtatVide titre="Rien à afficher pour cette période" message="Soit le calcul n'a pas encore eu lieu, soit il n'y a rien à compter. Aucun zéro n'est inventé."/>
                }.into_any(),
                Some(Ok(c)) => {
                    let lignes = lignes_comparaison(&c, &unite);
                    let diffusion: Vec<String> = c.actuelle.iter().filter(|v| v.diffusion != "publiable").map(|v| libelle_diffusion(&v.diffusion).to_string()).collect();
                    let a_precedente = c.periode_precedente_id.is_some() || !c.externe.is_empty();
                    let mention = c.mention.clone();
                    let repris = !c.externe.is_empty() && peut_retirer;
                    let code_rep = code_externe.get_value();
                    view! {
                        {mention.map(|m| view! { <p><Badge libelle=m ton=TonEtat::Avertissement/></p> })}
                        <table class="pil-tableau">
                            <caption class="ui-sr">"Valeurs de l'indicateur et comparaison à l'an dernier"</caption>
                            <thead><tr>
                                <th scope="col">"Cellule"</th>
                                <th scope="col" class="pil-nombre">"Période"</th>
                                <th scope="col" class="pil-nombre">"Même période l'an dernier"</th>
                                <th scope="col" class="pil-nombre">"Écart"</th>
                            </tr></thead>
                            <tbody>
                                {lignes.into_iter().map(|l| {
                                    let masque = l.actuelle == "—";
                                    let cacher = move |v: String| move || if discret.get() { "•••".to_string() } else { v.clone() };
                                    view! { <tr>
                                        <th scope="row">{l.libelle}</th>
                                        <td class={if masque { "pil-nombre pil-masque" } else { "pil-nombre" }}>{cacher(l.actuelle)}{l.raison.map(|r| view! { <span class="ui-sr">{r}</span> })}</td>
                                        <td class="pil-nombre">{cacher(l.precedente)}</td>
                                        <td class="pil-nombre">{cacher(l.variation.unwrap_or_else(|| "—".into()))}</td>
                                    </tr> }
                                }).collect_view()}
                            </tbody>
                        </table>
                        {repris.then(|| view! {
                            <p><Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                let c = code_rep.clone();
                                ecriture.lancer(async move {
                                    session::client().pil_externe_retirer(&c, periode).await?;
                                    Ok("Chiffres repris retirés.".to_string())
                                });
                            })>"Retirer les chiffres repris de l'ancien logiciel"</Bouton></p>
                        })}
                        {(!a_precedente).then(|| view! { <p>"La période équivalente de l'an dernier n'a pas été calculée : aucune comparaison n'est affichée."</p> })}
                        {(!diffusion.is_empty()).then(|| view! {
                            <Alerte niveau=Niveau::Info titre="Certaines cellules sont masquées">
                                <p>"Protection du secret statistique : une cellule trop petite, ou qui permettrait de retrouver une cellule masquée, n'est pas diffusée."</p>
                            </Alerte>
                        })}
                    }.into_any()
                }
            }}
        </section>
    }
}

/// IND-116 : l'évolution sur les périodes de même nature, en barres et en tableau.
#[component]
fn Evolution(code: String, periode: Uuid, unite: String, discret: RwSignal<bool>) -> impl IntoView {
    let serie = LocalResource::new(move || {
        let c = code.clone();
        async move { session::client().pil_serie(&c, periode).await }
    });
    view! {
        <details>
            <summary>"Évolution d'une période à l'autre"</summary>
            {move || match serie.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de l'évolution…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| serie.refetch())/> }.into_any(),
                Some(Ok(points)) if points.is_empty() => view! {
                    <EtatVide titre="Pas encore d'évolution" message="Aucune de ces périodes n'a été calculée."/>
                }.into_any(),
                Some(Ok(points)) => {
                    let grandeurs: Vec<Option<f64>> = points.iter().map(|p| grandeur(&p.valeur, &unite)).collect();
                    let barres = longueurs_barres(&grandeurs);
                    let unite = unite.clone();
                    view! {
                        <table class="pil-tableau">
                            <caption class="ui-sr">"Évolution de l'indicateur"</caption>
                            <thead><tr><th scope="col">"Période"</th><th scope="col" class="pil-nombre">"Valeur"</th><th scope="col">"Graphique"</th></tr></thead>
                            <tbody>
                                {points.into_iter().zip(barres).map(|(p, b)| {
                                    let texte = phrase_valeur(&p.valeur, &unite);
                                    let periode = format!("{} au {}", p.debut.format("%d/%m/%Y"), p.fin.format("%d/%m/%Y"));
                                    view! { <tr>
                                        <th scope="row">{periode}</th>
                                        <td class="pil-nombre">{move || if discret.get() { "•••".to_string() } else { texte.clone() }}</td>
                                        <td>{move || (!discret.get()).then(|| view! {
                                            <svg aria-hidden="true" width="100%" height="12"><rect width=format!("{b}%") height="12" fill="currentColor"></rect></svg>
                                        })}</td>
                                    </tr> }
                                }).collect_view()}
                            </tbody>
                        </table>
                    }.into_any()
                }
            }}
        </details>
    }
}

/// IND-154, IND-155 : recevoir le lundi les chiffres de son tableau.
#[component]
fn AbonnementResume() -> impl IntoView {
    let etat = LocalResource::new(|| async { session::client().pil_resume().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| etat.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || etat.get().and_then(Result::ok).map(|actif| view! {
            <label class="fgc-case">
                <input type="checkbox" checked=actif on:change=move |ev| {
                    let voulu = event_target_checked(&ev);
                    ecriture.lancer(async move {
                        session::client().pil_resume_regler(voulu).await?;
                        Ok(if voulu { "Résumé demandé chaque semaine." } else { "Résumé arrêté." }.to_string())
                    });
                }/>
                " Recevoir le résumé de mon tableau chaque semaine"
            </label>
        })}
    }
}

#[component]
fn TableauDeBord(
    periode: Uuid,
    catalogue: Vec<IndicateurDto>,
    version: RwSignal<u32>,
    discret: RwSignal<bool>,
    profil: RwSignal<String>,
) -> impl IntoView {
    let (droits, moteur) = (use_droits(), use_droits_moteur());
    let tableau = LocalResource::new(move || {
        let _ = version.get();
        let p = profil.get();
        async move { session::client().pil_tableau(&p, periode).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let catalogue = StoredValue::new(catalogue);
    // Le serveur dit quels profils la personne peut ouvrir : on ne propose que ceux-là, et le premier devient le choix.
    let permis = LocalResource::new(|| async { session::client().pil_profils().await });
    Effect::new(move |_| {
        if let Some(Ok(l)) = permis.get() {
            if !l.iter().any(|p| *p == profil.get_untracked()) {
                if let Some(p) = l.first() {
                    profil.set(p.clone());
                }
            }
        }
    });
    view! {
        <section aria-labelledby="pil-tableau">
            <h2 id="pil-tableau" class="vs-section-titre">"Tableau de bord"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || permis.get().and_then(Result::ok).map(|l| {
                let options = PROFILS.iter().filter(|(v, _)| l.iter().any(|p| p == v)).map(|(v, l)| (v.to_string(), l.to_string())).collect::<Vec<_>>();
                view! { <Selection id="pil-profil" libelle="Profil" valeur=profil options=options/> }
            })}
            {move || match tableau.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du tableau…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
                Some(Ok(t)) if t.tuiles.is_empty() => view! { <EtatVide titre="Aucune tuile pour ce profil" message="Le modèle de ce profil ne contient pas encore d'indicateur disponible."/> }.into_any(),
                Some(Ok(t)) => view! {
                    <ul class="pil-tuiles">
                        {t.tuiles.into_iter().map(|u| {
                            let unite = catalogue.with_value(|c| unite_de(c, &u.code).to_string());
                            let valeur = match &u.valeurs {
                                None => "Indisponible".to_string(),
                                Some(v) => v.iter().find(|x| x.modalite_id.is_none()).map(|x| phrase_valeur(x, &unite)).unwrap_or_else(|| "—".into()),
                            };
                            let page = page_du_domaine(&u.code);
                            let code = u.code.clone();
                            view! { <li class=format!("pil-tuile pil-tuile--{}", u.largeur)>
                                <h3>{u.libelle}</h3>
                                {u.mention.clone().map(|m| view! { <p class="champ-aide">{m}</p> })}
                                <p class="pil-tuile__valeur">{move || if discret.get() { "•••".to_string() } else { valeur.clone() }}</p>
                                <Fiche code=u.code.clone()/>
                                {move || page.filter(|a| entrees_avec_moteur(droits.get(), &moteur.get()).iter().any(|e| e.href == *a))
                                    .map(|a| view! { <p><a href=a>"Ouvrir le module"</a></p> })}
                                {u.epinglee.then(|| view! {
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        let c = code.clone();
                                        ecriture.lancer(async move {
                                            session::client().pil_desepingler(&c).await?;
                                            Ok("Retiré de mon tableau.".to_string())
                                        });
                                    })>"Retirer l'épingle"</Bouton>
                                })}
                            </li> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// La fiche « ⓘ » d'un indicateur : lue à l'ouverture seulement.
#[component]
fn Fiche(code: String) -> impl IntoView {
    let ouverte = RwSignal::new(false);
    let code = StoredValue::new(code);
    let fiche = LocalResource::new(move || {
        let voir = ouverte.get();
        async move {
            if voir {
                Some(session::client().pil_fiche(&code.get_value()).await)
            } else {
                None
            }
        }
    });
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouverte.update(|o| *o = !*o))>"Que mesure ce chiffre ?"</Bouton>
        {move || fiche.get().flatten().map(|r| match r {
            Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
            Ok(f) => {
                let v = f.versions.first().cloned();
                let anciennes: Vec<_> = f.versions.iter().skip(1).cloned().collect();
                view! {
                    <dl class="pil-fiche">
                        {v.map(|v| view! {
                            <dt>"Définition"</dt><dd>{v.definition}</dd>
                            {v.formule.map(|x| view! { <dt>"Formule"</dt><dd>{x}</dd> })}
                            {v.denominateur.map(|x| view! { <dt>"Dénominateur"</dt><dd>{x}</dd> })}
                            <dt>"Version"</dt><dd>{format!("{} depuis le {}", v.version, v.valide_du)}</dd>
                        })}
                        <dt>"Source"</dt><dd>{f.source}</dd>
                        <dt>"Secret statistique"</dt><dd>{format!("Masqué sous {} personnes.", f.seuil_k)}</dd>
                    </dl>
                    {(!anciennes.is_empty()).then(|| view! {
                        <details>
                            <summary>"Comparer avec les versions précédentes"</summary>
                            <ul>{anciennes.into_iter().map(|v| view! { <li>{format!("Version {} (depuis le {}) : {}", v.version, v.valide_du, v.definition)}</li> }).collect_view()}</ul>
                            <p class="champ-aide">"Un chiffre calculé avec une autre version ne se compare pas directement."</p>
                        </details>
                    })}
                }.into_any()
            }
        })}
    }
}
