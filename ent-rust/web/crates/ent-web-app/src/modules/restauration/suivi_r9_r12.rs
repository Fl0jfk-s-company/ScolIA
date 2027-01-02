//! Gaspillage, hygiène et comptes de la restauration (socle 40, lots R9 et R12).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Pesées, indicateurs, dons, EGalim | `/web/repas/gaspillage` | pesées : self ; le reste : `repas.gerer` |
//! | Plats témoins et températures | `/web/repas/hygiene` | self ou gestion |
//! | Rapprochement prestataire, droits constatés | `/web/repas/comptes` | gestion ou lecture de la facturation |

use chrono::{Datelike, Duration, NaiveDate};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Statistique,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::prevision_r3::options_services;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

/// « 12,5 » ou « 12.5 » en dixièmes (125). Un seul chiffre après la virgule.
pub fn lire_dixiemes(s: &str) -> Option<i32> {
    let s = s.trim().replace(',', ".");
    let (negatif, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.as_str()),
    };
    let (ent, dec) = s.split_once('.').unwrap_or((s, "0"));
    if ent.is_empty()
        || dec.len() != 1
        || !ent.chars().chain(dec.chars()).all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let v = ent
        .parse::<i32>()
        .ok()?
        .checked_mul(10)?
        .checked_add(dec.parse().ok()?)?;
    Some(if negatif { -v } else { v })
}

fn ecrire_dixiemes(v: i32) -> String {
    let signe = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    format!("{signe}{},{}", a / 10, a % 10)
}

fn euros(c: i64) -> String {
    let signe = if c < 0 { "-" } else { "" };
    let a = c.unsigned_abs();
    format!("{signe}{},{:02} €", a / 100, a % 100)
}

/// Services actifs en liste, puis le contenu qui en dépend.
#[component]
fn AvecServices(rendu: fn(Vec<(String, String)>) -> AnyView) -> impl IntoView {
    let services = LocalResource::new(|| async { session::client().activites_repas().await });
    view! {
        {move || match services.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des services…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| services.refetch())/>
            }.into_any(),
            Some(Ok(l)) => {
                let options = options_services(&l);
                if options.is_empty() {
                    view! { <EtatVide titre="Aucun service" message="Créez d'abord un service dans les réglages."/> }.into_any()
                } else {
                    rendu(options)
                }
            }
        }}
    }
}

fn rendu_pesee(options: Vec<(String, String)>) -> AnyView {
    view! { <FormPesee options=options/> }.into_any()
}

fn rendu_temoins(options: Vec<(String, String)>) -> AnyView {
    view! { <Temoins options=options/> }.into_any()
}

// ───────────────────────────────────── Gaspillage ─────────────────────────────────────

#[component]
pub fn PageGaspillage() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    view! {
        <Title text="Gaspillage et EGalim"/>
        <EnTetePage
            surtitre="Cantine".to_string()
            titre="Gaspillage et EGalim".to_string()
            sous_titre="Ce qui est jeté, ce qui est servi, et ce qu'il faut publier chaque année.".to_string()
        />
        {move || {
            let m = moteur.get();
            if !(m.peut_scanner_repas() || m.peut_gerer_repas()) {
                return view! { <EtatVide titre="Écran réservé" message="Réservé à la restauration."/> }.into_any();
            }
            let gerer = m.peut_gerer_repas();
            view! {
                <AvecServices rendu=rendu_pesee/>
                <Pesees version=version/>
                {gerer.then(|| view! { <Indicateurs/> <Commission/> <Dons/> <Egalim/> <SignalCpe/> })}
            }.into_any()
        }}
    }
}

#[component]
fn FormPesee(options: Vec<(String, String)>) -> impl IntoView {
    let service = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let nature = RwSignal::new("assiettes".to_string());
    let grammes = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    view! {
        <section class="classe-section">
            <h2>"Pesée du service d'aujourd'hui"</h2>
            <Selection id="pesee-service" libelle="Service" valeur=service options=options/>
            <Selection id="pesee-nature" libelle="Quoi" valeur=nature options=vec![
                ("assiettes".to_string(), "Restes d'assiettes".to_string()),
                ("prepare_non_servi".to_string(), "Préparé et non servi".to_string()),
                ("pain".to_string(), "Pain".to_string()),
                ("autre".to_string(), "Autre".to_string()),
            ]/>
            <ChampTexte id="pesee-grammes" libelle="Poids en grammes" valeur=grammes/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| {
                    let (Ok(a), Ok(g)) = (service.get_untracked().parse::<Uuid>(), grammes.get_untracked().trim().parse::<i32>()) else {
                        ecriture.erreur.set(Some("Saisissez un poids en grammes.".to_string()));
                        return;
                    };
                    let n = nature.get_untracked();
                    ecriture.lancer(async move {
                        session::client().repas_peser(a, aujourdhui(), &n, g).await?;
                        grammes.set(String::new());
                        Ok("Pesée enregistrée.".to_string())
                    })
                })>"Enregistrer la pesée"</Bouton>
        </section>
    }
}

#[component]
fn Pesees(version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let fin = aujourdhui();
            session::client()
                .repas_pesees(fin - Duration::days(14), fin)
                .await
        }
    });
    view! {
        <section class="classe-section">
            <h2>"Pesées des quinze derniers jours"</h2>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| version.update(|v| *v += 1))>"Actualiser"</Bouton>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune pesée."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|p| {
                            let id = p.id;
                            view! {
                                <li class="ui-liste__element"><div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{format!("{} — {} g", date_longue(p.jour), p.grammes)}</span>
                                    <span class="ui-liste__detail">{p.nature.replace('_', " ")}</span>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().repas_pesee_annuler(id).await?;
                                            Ok("Pesée annulée.".to_string())
                                        })
                                    })>"Annuler"</Bouton>
                                </div></li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Indicateurs() -> impl IntoView {
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    Effect::new(move |_| {
        let j = aujourdhui();
        // Depuis le début de l'année scolaire.
        let annee = if j.month() >= 9 {
            j.year()
        } else {
            j.year() - 1
        };
        du.set(
            NaiveDate::from_ymd_opt(annee, 9, 1)
                .map(|d| d.to_string())
                .unwrap_or_default(),
        );
        au.set(j.to_string());
    });
    let lu = LocalResource::new(move || {
        let p = (
            du.get().parse::<NaiveDate>().ok(),
            au.get().parse::<NaiveDate>().ok(),
        );
        async move {
            match p {
                (Some(d), Some(a)) => session::client().repas_indicateurs(d, a).await.map(Some),
                _ => Ok(None),
            }
        }
    });
    view! {
        <section class="classe-section">
            <h2>"Indicateurs et diagnostic"</h2>
            <ChampTexte id="ind-du" libelle="Du" genre="date" valeur=du/>
            <ChampTexte id="ind-au" libelle="Au" genre="date" valeur=au/>
            {move || match lu.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=3 libelle="Calcul…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
                }.into_any(),
                Some(Ok(Some(i))) => {
                    let servis = i.repas_servis.to_string();
                    let kilos = ecrire_dixiemes(i32::try_from(i.grammes_total / 100).unwrap_or(i32::MAX));
                    let ratio = i.grammes_par_repas.map(|g| format!("{g} g")).unwrap_or_else(|| "—".to_string());
                    let ecart = format!("{} / {}", i.repas_servis_compares, i.repas_prevus_compares);
                    let resa = format!("{} / {}", i.reservations_non_honorees, i.reservations);
                    view! {
                        <div class="ui-grille-stats">
                            <Statistique libelle="Repas servis" valeur=Signal::derive(move || servis.clone())/>
                            <Statistique libelle="Restes pesés (kg)" valeur=Signal::derive(move || kilos.clone())/>
                            <Statistique libelle="Restes par repas" valeur=Signal::derive(move || ratio.clone())/>
                            <Statistique libelle="Servis / prévus" valeur=Signal::derive(move || ecart.clone())/>
                            <Statistique libelle="Réservations non honorées" valeur=Signal::derive(move || resa.clone())/>
                        </div>
                        <h3>"Diagnostic prérempli"</h3>
                        <pre>{i.diagnostic}</pre>
                    }.into_any()
                }
            }}
        </section>
    }
}

/// RES-241 : plaintes et propositions des six derniers mois, avec la suite décidée en commission.
#[component]
fn Commission() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let nature = RwSignal::new("plainte".to_string());
    let texte = RwSignal::new(String::new());
    let remarques = LocalResource::new(move || {
        version.get();
        async {
            session::client()
                .repas_remarques(aujourdhui() - Duration::days(183), aujourdhui())
                .await
        }
    });
    let noter = Callback::new(move |_| {
        let (n, t) = (nature.get_untracked(), texte.get_untracked());
        ecriture.lancer(async move {
            session::client().repas_remarque_noter(&n, &t).await?;
            texte.set(String::new());
            Ok("Remarque notée.".to_string())
        });
    });
    view! {
        <section class="per-carte">
            <h2>"Commission des menus"</h2>
            {move || remarques.get().and_then(Result::ok).map(|l| l.into_iter().map(|r| {
                let champ = |c: &str| r[c].as_str().unwrap_or_default().to_string();
                let id = champ("id");
                let titre = format!("{} : {}", if champ("nature") == "plainte" { "Plainte" } else { "Proposition" }, champ("texte"));
                let suite = RwSignal::new(champ("suite"));
                let ident = format!("suite-{id}");
                let enregistrer = Callback::new(move |_| {
                    let (id, s) = (id.clone(), suite.get_untracked());
                    ecriture.lancer(async move {
                        session::client().repas_remarque_suite(&id, &s).await?;
                        Ok("Suite enregistrée.".to_string())
                    });
                });
                view! {
                    <p>{titre}</p>
                    <ChampTexte id=ident libelle="Suite donnée" valeur=suite/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer la suite"</Bouton>
                }
            }).collect_view())}
            <Selection id="remarque-nature" libelle="Nature" valeur=nature options=vec![
                ("plainte".to_string(), "Plainte".to_string()), ("proposition".to_string(), "Proposition".to_string())]/>
            <ChampTexte id="remarque-texte" libelle="Remarque entendue" valeur=texte/>
            <Bouton en_cours=ecriture.en_cours on_click=noter>"Noter"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

/// RES-225 : signal facultatif au CPE, désactivé au départ.
#[component]
fn SignalCpe() -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let actuel = LocalResource::new(|| async { session::client().repas_signal_cpe().await });
    view! {
        {move || actuel.get().and_then(Result::ok).map(|j| {
            let jours = RwSignal::new(j.to_string());
            let enregistrer = Callback::new(move |_| {
                let Some(n) = jours.get_untracked().trim().parse::<i64>().ok().filter(|n| (0..=15).contains(n)) else {
                    ecriture.erreur.set(Some("Indiquez un nombre de jours entre 0 et 15.".into()));
                    return;
                };
                ecriture.lancer(async move {
                    session::client().repas_signal_cpe_regler(n).await?;
                    Ok("Réglage enregistré.".to_string())
                });
            });
            view! {
                <details class="per-carte">
                    <summary>"Signal au CPE quand un élève ne passe plus au self"</summary>
                    <ChampTexte id="signal-cpe-jours" libelle="Jours de repas manqués en étant présent en cours (0 : pas de signal)" valeur=jours genre="number"/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
                    <RetourEcriture ecriture=ecriture/>
                </details>
            }
        })}
    }
}

#[component]
fn Dons() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let association = RwSignal::new(String::new());
    let grammes = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let fin = aujourdhui();
            session::client()
                .repas_dons(fin - Duration::days(365), fin)
                .await
        }
    });
    view! {
        <section class="classe-section">
            <h2>"Registre des dons"</h2>
            <ChampTexte id="don-association" libelle="Association" valeur=association/>
            <ChampTexte id="don-grammes" libelle="Poids en grammes" valeur=grammes/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let Ok(g) = grammes.get_untracked().trim().parse::<i32>() else {
                    ecriture.erreur.set(Some("Saisissez un poids en grammes.".to_string()));
                    return;
                };
                let a = association.get_untracked();
                ecriture.lancer(async move {
                    session::client().repas_don(aujourdhui(), &a, g).await?;
                    grammes.set(String::new());
                    Ok("Don inscrit au registre.".to_string())
                })
            })>"Inscrire le don d'aujourd'hui"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|d| view! {
                        <li>{format!("{} : {} — {} g", date_longue(d.jour), d.association, d.grammes)}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Egalim() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let annee = RwSignal::new(String::new());
    let durable = RwSignal::new(String::new());
    let bio = RwSignal::new(String::new());
    let source = RwSignal::new("teledeclaration".to_string());
    Effect::new(move |_| annee.set((aujourdhui().year() - 1).to_string()));
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().repas_egalim().await }
    });
    view! {
        <section class="classe-section">
            <h2>"Produits durables et bio (EGalim)"</h2>
            <ChampTexte id="egalim-annee" libelle="Année civile" valeur=annee/>
            <ChampTexte id="egalim-durable" libelle="Part durable et de qualité (%)" valeur=durable/>
            <ChampTexte id="egalim-bio" libelle="Dont part bio (%)" valeur=bio/>
            <Selection id="egalim-source" libelle="Source" valeur=source options=vec![
                ("teledeclaration".to_string(), "Télédéclaration ma-cantine".to_string()),
                ("achats".to_string(), "Achats".to_string()),
            ]/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let lu = (
                    annee.get_untracked().trim().parse::<i16>().ok(),
                    lire_dixiemes(&durable.get_untracked()),
                    lire_dixiemes(&bio.get_untracked()),
                );
                let (Some(a), Some(d), Some(b)) = lu else {
                    ecriture.erreur.set(Some("Saisissez l'année et les deux parts.".to_string()));
                    return;
                };
                let s = source.get_untracked();
                ecriture.lancer(async move {
                    session::client().repas_egalim_poser(a, d, b, &s).await?;
                    Ok("Parts enregistrées.".to_string())
                })
            })>"Enregistrer"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    {l.into_iter().map(|x| view! {
                        <div class="ui-carte"><p><strong>{x.annee.to_string()}</strong></p><p>{x.information}</p></div>
                    }).collect_view()}
                }.into_any(),
            }}
        </section>
    }
}

// ───────────────────────────────────── Hygiène ─────────────────────────────────────

#[component]
pub fn PageHygiene() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Hygiène de la cuisine"/>
        <EnTetePage
            surtitre="Cantine".to_string()
            titre="Hygiène de la cuisine".to_string()
            sous_titre="Plats témoins et relevés de température.".to_string()
        />
        {move || {
            let m = moteur.get();
            if !(m.peut_scanner_repas() || m.peut_gerer_repas()) {
                return view! { <EtatVide titre="Écran réservé" message="Réservé à la restauration."/> }.into_any();
            }
            view! {
                <AvecServices rendu=rendu_temoins/>
                <Temperatures/>
            }.into_any()
        }}
    }
}

#[component]
fn Temoins(options: Vec<(String, String)>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let service = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let libelle = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().repas_temoins().await }
    });
    view! {
        <section class="classe-section">
            <h2>"Plats témoins"</h2>
            <Selection id="temoin-service" libelle="Service" valeur=service options=options/>
            <ChampTexte id="temoin-plat" libelle="Plat prélevé aujourd'hui" valeur=libelle/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
                let Ok(a) = service.get_untracked().parse::<Uuid>() else { return };
                let l = libelle.get_untracked();
                ecriture.lancer(async move {
                    session::client().repas_temoin(a, aujourdhui(), &l).await?;
                    libelle.set(String::new());
                    Ok("Plat témoin consigné.".to_string())
                })
            })>"Consigner"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|t| {
                            let id = t.id;
                            let eliminable = t.elimine_le.is_none() && aujourdhui() > t.conserve_jusqu_au;
                            let etat = if t.elimine_le.is_some() {
                                "éliminé".to_string()
                            } else {
                                format!("à conserver jusqu'au {}", date_longue(t.conserve_jusqu_au))
                            };
                            view! {
                                <li class="ui-liste__element"><div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{format!("{} — {}", date_longue(t.jour), t.libelle)}</span>
                                    <span class="ui-liste__detail">{etat}</span>
                                    {eliminable.then(|| view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().repas_temoin_eliminer(id).await?;
                                                Ok("Élimination notée.".to_string())
                                            })
                                        })>"Noter l'élimination"</Bouton>
                                    })}
                                </div></li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Temperatures() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let point = RwSignal::new("froid".to_string());
    let equipement = RwSignal::new(String::new());
    let valeur = RwSignal::new(String::new());
    let action = RwSignal::new(String::new());
    let alerte = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let fin = aujourdhui();
            session::client()
                .repas_temperatures(fin - Duration::days(14), fin)
                .await
        }
    });
    view! {
        <section class="classe-section">
            <h2>"Températures"</h2>
            <Selection id="temp-point" libelle="Contrôle" valeur=point options=vec![
                ("reception".to_string(), "Réception".to_string()),
                ("froid".to_string(), "Stockage froid".to_string()),
                ("congelation".to_string(), "Congélation".to_string()),
                ("chaud".to_string(), "Maintien au chaud".to_string()),
            ]/>
            <ChampTexte id="temp-equipement" libelle="Équipement ou produit" valeur=equipement/>
            <ChampTexte id="temp-valeur" libelle="Température (°C)" valeur=valeur/>
            <ChampTexte id="temp-action" libelle="Action corrective (obligatoire si hors seuil)" valeur=action/>
            {move || alerte.get().then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Dernier relevé hors seuil : action corrective notée."/>
            })}
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
                let Some(v) = lire_dixiemes(&valeur.get_untracked()) else {
                    ecriture.erreur.set(Some("Saisissez une température, par exemple 3,5.".to_string()));
                    return;
                };
                let (p, e, a) = (point.get_untracked(), equipement.get_untracked(), action.get_untracked());
                ecriture.lancer(async move {
                    let corrective = (!a.trim().is_empty()).then_some(a.as_str());
                    let r = session::client().repas_temperature(aujourdhui(), &p, &e, v, corrective).await?;
                    alerte.set(!r.conforme);
                    valeur.set(String::new());
                    action.set(String::new());
                    Ok("Relevé enregistré.".to_string())
                })
            })>"Enregistrer le relevé"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|t| view! {
                        <li>{format!("{} — {} {} : {} °C {}{}", date_longue(t.jour), t.point, t.equipement,
                            ecrire_dixiemes(t.dixiemes), if t.conforme { "conforme" } else { "HORS SEUIL" },
                            t.action_corrective.map(|a| format!(" ({a})")).unwrap_or_default())}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

// ───────────────────────────────────── Comptes ─────────────────────────────────────

#[component]
pub fn PageComptesRepas() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Comptes de la cantine"/>
        <EnTetePage
            surtitre="Cantine".to_string()
            titre="Comptes de la cantine".to_string()
            sous_titre="Rapprochement avec le prestataire et droits constatés à reporter dans Op@le.".to_string()
        />
        {move || {
            let m = moteur.get();
            let facturation = m.peut_lire_facturation();
            if !(facturation || m.peut_gerer_repas()) {
                return view! { <EtatVide titre="Écran réservé" message="Réservé à la gestion et à la comptabilité."/> }.into_any();
            }
            view! {
                <Rapprochement/>
                {facturation.then(|| view! { <DroitsConstates/> })}
            }.into_any()
        }}
    }
}

#[component]
fn Rapprochement() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let mois = RwSignal::new(String::new());
    let factures = RwSignal::new(String::new());
    Effect::new(move |_| {
        // Le mois précédent.
        let fin = aujourdhui().with_day(1).map(|d| d - Duration::days(1));
        mois.set(
            fin.and_then(|d| d.with_day(1))
                .map(|d| d.to_string())
                .unwrap_or_default(),
        );
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let lu = LocalResource::new(move || {
        let _ = version.get();
        let m = mois.get().parse::<NaiveDate>().ok();
        async move {
            match m {
                Some(m) => session::client().repas_rapprochement(m).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section class="classe-section">
            <h2>"Rapprochement avec le prestataire"</h2>
            <ChampTexte id="rappro-mois" libelle="Mois (choisir un jour du mois)" genre="date" valeur=mois/>
            {move || match lu.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
                }.into_any(),
                Some(Ok(Some(r))) => view! {
                    <p>{format!("Repas servis comptés : {}", r.repas_comptes)}</p>
                    {r.repas_factures.map(|f| view! { <p>{format!("Repas facturés : {f}")}</p> })}
                    {r.ecart.map(|e| view! { <p>{format!("Écart facturé moins servi : {e:+}")}</p> })}
                }.into_any(),
            }}
            <ChampTexte id="rappro-factures" libelle="Repas facturés par le prestataire" valeur=factures/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let (Ok(m), Ok(n)) = (mois.get_untracked().parse::<NaiveDate>(), factures.get_untracked().trim().parse::<i32>()) else {
                    ecriture.erreur.set(Some("Choisissez le mois et saisissez la quantité facturée.".to_string()));
                    return;
                };
                ecriture.lancer(async move {
                    session::client().repas_rapprocher(m, n).await?;
                    Ok("Rapprochement validé.".to_string())
                })
            })>"Valider le mois"</Bouton>
        </section>
    }
}

#[component]
fn DroitsConstates() -> impl IntoView {
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    Effect::new(move |_| {
        let j = aujourdhui();
        du.set(j.with_day(1).map(|d| d.to_string()).unwrap_or_default());
        au.set(j.to_string());
    });
    let periode = move || {
        Some((
            du.get().parse::<NaiveDate>().ok()?,
            au.get().parse::<NaiveDate>().ok()?,
        ))
    };
    let lu = LocalResource::new(move || {
        let p = periode();
        async move {
            match p {
                Some((d, a)) => session::client()
                    .repas_droits_constates(d, a)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section class="classe-section">
            <h2>"Droits constatés de la restauration"</h2>
            <p class="texte-attenue">"Les factures émises sur la période, à reporter dans Op@le."</p>
            <ChampTexte id="droits-du" libelle="Du" genre="date" valeur=du/>
            <ChampTexte id="droits-au" libelle="Au" genre="date" valeur=au/>
            {move || periode().map(|(d, a)| view! {
                <a class="ui-btn ui-btn--secondaire" href=format!("/web/api/repas/droits-constates.csv?du={d}&au={a}")
                    download="droits-constates-restauration.csv">"Télécharger le tableur"</a>
            })}
            {move || match lu.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
                }.into_any(),
                Some(Ok(Some(l))) => {
                    let total: i64 = l.iter().map(|x| x.montant_centimes).sum();
                    view! {
                        <p><strong>{format!("Total : {}", euros(total))}</strong></p>
                        <ul>{l.into_iter().map(|x| view! {
                            <li>{format!("{} du {} — {} — {} : {}", x.facture, date_longue(x.emise_le), x.eleve,
                                x.libelle, euros(x.montant_centimes))}</li>
                        }).collect_view()}</ul>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dixiemes_lus_et_ecrits() {
        assert_eq!(lire_dixiemes("3,5"), Some(35));
        assert_eq!(lire_dixiemes("-18"), Some(-180));
        assert_eq!(lire_dixiemes("52.3"), Some(523));
        assert_eq!(lire_dixiemes("3,55"), None);
        assert_eq!(lire_dixiemes("abc"), None);
        assert_eq!(ecrire_dixiemes(-5), "-0,5");
        assert_eq!(euros(-1205), "-12,05 €");
    }
}
