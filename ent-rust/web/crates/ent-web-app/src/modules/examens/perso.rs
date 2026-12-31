//! Écrans personnels des examens : « Mes convocations » (élève et responsables, `/web/examens/mes-convocations`) et
//! « Mes surveillances » (personnel, `/web/examens/mes-surveillances`). Le serveur ne renvoie que ce que la personne a le
//! droit de voir (jamais la liste des candidats à un surveillant, jamais le motif d'une mesure).

use ent_web_ui::{Alerte, Badge, Bouton, EnTetePage, EtatVide, Niveau, Squelette, TonEtat};
use leptos::prelude::*;
use leptos_meta::Title;

use super::commun::GardeExamens;
use super::modele::{date_courte, debut_texte_utc, duree_texte, heure_texte_utc};
use super::organisation_modele::{libelle_role, trier_convocations, trier_mes_surveillances};
use super::sujets_copies::libelle_variante;
use crate::modules::cahier::fichiers::ouvrir_adresse;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session as session_web;
use crate::noyau::temps::a_paris;

#[component]
pub fn PageMesConvocationsExamens() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session_web::client().examens_mes_convocations().await });
    view! {
        <Title text="Mes convocations aux examens"/>
        <EnTetePage titre="Mes convocations" sous_titre="Les épreuves à venir : jour, heure, salle, table, matériel."/>
        <nav class="exa-liens" aria-label="Autres pages d'examens">
            <a href="/web/examens/mes-inscriptions">"Mes inscriptions (à signer)"</a>
            " · "
            <a href="/web/examens/mes-certifications">"Mes certifications (Pix, ASSR, PSC1…)"</a>
            " · "
            <a href="/web/examens/mes-demandes-amenagement">"Demandes d'aménagement"</a>
            " · "
            <a href="/web/examens/mes-invitations">"Cérémonie de remise"</a>
        </nav>
        <CalendrierEpreuves/>
        <SujetsPublies/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des convocations…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune convocation" message="Aucune convocation n'est publiée pour le moment. Une épreuve apparaît ici dès que la place est attribuée."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {trier_convocations(&l).into_iter().map(|c| view! {
                        <li class="jvs-ligne exa-ligne">
                            <h2 class="exa-ligne__titre">{c.libelle.clone()}</h2>
                            {c.modifiee.then(|| view! { <Badge libelle="Modifiée depuis la première publication" ton=TonEtat::Avertissement/> })}
                            <p>{format!("{} · {}", debut_texte_utc(c.debut), duree_texte(c.duree_minutes))}</p>
                            <p>{format!("Salle {} · table {}", c.salle, c.numero_table)}</p>
                            {c.materiel.clone().map(|m| view! { <p class="texte-attenue">{format!("Matériel : {m}")}</p> })}
                            {(!c.mesures.is_empty()).then(|| view! {
                                <p class="texte-attenue">{format!("Aménagements prévus : {}", c.mesures.join(", "))}</p>
                            })}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
pub fn PageMesSurveillances() -> impl IntoView {
    view! {
        <Title text="Mes surveillances"/>
        <GardeExamens titre="Mes surveillances" sous_titre="Les salles où vous êtes affecté, avec le créneau et votre rôle.">
            <p><a href="/web/examens/mes-copies">"Mes copies d'examen à corriger"</a></p>
            <ErrataRecus/>
            <Liste/>
            <CalendrierEpreuves/>
            <BanqueSujets/>
        </GardeExamens>
    }
}

#[component]
fn Liste() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_mes_surveillances().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos surveillances…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune surveillance" message="Vous n'êtes affecté à aucune surveillance."/>
            }.into_any(),
            Some(Ok(l)) => {
                let maintenant = chrono::Utc::now();
                view! {
                    <Alerte niveau=Niveau::Info titre="Seuls la salle, le créneau et votre rôle sont montrés : la liste des candidats reste à la gestion."/>
                    <ul class="jvs-liste">
                        {trier_mes_surveillances(&l, maintenant).into_iter().map(|s| view! {
                            <li class="jvs-ligne exa-ligne">
                                <h2 class="exa-ligne__titre">{s.libelle_epreuve.clone()}</h2>
                                <Badge libelle=libelle_role(&s.role) ton=TonEtat::Info/>
                                <p>{format!(
                                    "{} · de {} à {} · salle {}",
                                    date_courte(a_paris(s.debut).date()),
                                    heure_texte_utc(s.debut),
                                    heure_texte_utc(s.fin),
                                    s.salle
                                )}</p>
                                {{
                                    let (sid, demande) = (s.id, s.echange_demande);
                                    (s.debut > maintenant).then(|| view! {
                                        {demande.then(|| view! { <p class="texte-attenue">"Proposée à la reprise à vos collègues."</p> })}
                                        <Bouton variante=ent_web_ui::Variante::Secondaire en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session_web::client().examens_echange_demander(sid, !demande).await?;
                                                Ok(if demande { "Proposition retirée." } else { "Vos collègues peuvent la reprendre." }.to_string())
                                            }))>{if demande { "Retirer ma proposition" } else { "Chercher un remplaçant" }}</Bouton>
                                    })
                                }}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
        <Reprises ecriture=ecriture version=version/>
    }
}

/// Surveillances que des collègues proposent de céder (EXA-152).
#[component]
fn Reprises(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let ouverts = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_echanges().await }
    });
    view! {
        {move || match ouverts.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section aria-labelledby="exa-reprises">
                    <h2 id="exa-reprises" class="vs-section-titre">"Surveillances à reprendre"</h2>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|e| { let id = e.surveillance_id; view! {
                            <li class="jvs-ligne exa-ligne">
                                <h3 class="exa-ligne__titre">{e.libelle_epreuve.clone()}</h3>
                                <p>{format!(
                                    "{} · de {} à {} · salle {} · {} · proposée par {}",
                                    date_courte(a_paris(e.debut).date()),
                                    heure_texte_utc(e.debut),
                                    heure_texte_utc(e.fin),
                                    e.salle,
                                    libelle_role(&e.role),
                                    e.demandeur
                                )}</p>
                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session_web::client().examens_echange_reprendre(id).await?;
                                    Ok("La surveillance est à vous.".to_string())
                                }))>"Je la prends"</Bouton>
                            </li>
                        }}).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Errata publiés pour les épreuves que l'on surveille (EXA-422) : à lire et à signaler comme lus.
#[component]
fn ErrataRecus() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let errata = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_mes_errata().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match errata.get() {
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| errata.refetch())/> }.into_any(),
            Some(Ok(l)) if !l.is_empty() => view! {
                <section aria-labelledby="exa-errata-recus">
                    <h2 id="exa-errata-recus" class="vs-section-titre">"Errata à annoncer en salle"</h2>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|e| { let id = e.id; view! {
                            <li class="jvs-ligne exa-ligne">
                                <h3 class="exa-ligne__titre">{format!("{}, erratum n° {}", e.libelle_epreuve, e.numero)}</h3>
                                <p>{e.texte.clone()}</p>
                                {if e.lu {
                                    view! { <Badge libelle="Lu" ton=TonEtat::Neutre/> }.into_any()
                                } else {
                                    view! {
                                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session_web::client().examens_erratum_lu(id).await?;
                                            Ok("Lecture enregistrée.".to_string())
                                        }))>"J'ai lu"</Bouton>
                                    }.into_any()
                                }}
                            </li>
                        }}).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Sujets et corrigés publiés après l'épreuve (élève et titulaires).
#[component]
fn SujetsPublies() -> impl IntoView {
    let publies =
        LocalResource::new(|| async { session_web::client().examens_mes_sujets_publies().await });
    view! {
        {move || match publies.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section aria-labelledby="exa-publies">
                    <h2 id="exa-publies" class="vs-section-titre">"Sujets et corrigés publiés"</h2>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|s| view! {
                            <li class="jvs-ligne exa-ligne">
                                <h3 class="exa-ligne__titre">{format!("{} : {}", s.libelle, libelle_variante(&s.variante))}</h3>
                                <Telecharger sujet=s.sujet_id/>
                            </li>
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| publies.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// EXA-129 : les épreuves des calendriers publiés, avant même que la salle soit connue.
#[component]
fn CalendrierEpreuves() -> impl IntoView {
    let donnees =
        LocalResource::new(|| async { session_web::client().examens_mes_epreuves().await });
    view! {
        {move || match donnees.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section aria-labelledby="exa-calendrier">
                    <h2 id="exa-calendrier" class="vs-section-titre">"Calendrier des épreuves"</h2>
                    <ul class="jvs-liste">{l.into_iter().map(|e| view! {
                        <li class="jvs-ligne exa-ligne">
                            <p><strong>{e.libelle}</strong>{e.eleve.map(|n| format!(" · {n}"))}</p>
                            <p>{format!("{} · {}", debut_texte_utc(e.debut), duree_texte(e.duree_minutes))}</p>
                            <p class="texte-attenue">{match e.materiel {
                                Some(m) => format!("{} · Matériel : {m}", e.session),
                                None => e.session,
                            }}</p>
                        </li>
                    }).collect_view()}</ul>
                </section>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// EXA-180 : les anciens sujets de l'établissement, rangés par matière. Chaque téléchargement est inscrit au journal.
#[component]
fn BanqueSujets() -> impl IntoView {
    let donnees =
        LocalResource::new(|| async { session_web::client().examens_banque_sujets().await });
    view! {
        {move || match donnees.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section aria-labelledby="exa-banque">
                    <h2 id="exa-banque" class="vs-section-titre">"Banque de sujets"</h2>
                    <ul class="jvs-liste">{l.into_iter().map(|s| view! {
                        <li class="jvs-ligne exa-ligne">
                            <h3 class="exa-ligne__titre">{format!("{} : {}", s.epreuve, libelle_variante(&s.variante))}</h3>
                            <p class="texte-attenue">{format!("{} · {} · {}", s.matiere.unwrap_or_else(|| "Sans matière".into()), s.session, debut_texte_utc(s.debut))}</p>
                            <TelechargerBanque sujet=s.sujet_id/>
                        </li>
                    }).collect_view()}</ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn TelechargerBanque(sujet: uuid::Uuid) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Bouton variante=ent_web_ui::Variante::Secondaire en_cours=ecriture.en_cours
            on_click=Callback::new(move |_| ecriture.lancer(async move {
                let c = session_web::client();
                let url = c.examens_banque_lien(sujet).await?;
                ouvrir_adresse(&c.adresse_signee(&url)).map_err(ent_web_api::ApiError::Conflit)?;
                Ok("Téléchargement lancé et inscrit au journal.".to_string())
            }))>"Télécharger (journalisé)"</Bouton>
    }
}

#[component]
fn Telecharger(sujet: uuid::Uuid) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Bouton variante=ent_web_ui::Variante::Secondaire en_cours=ecriture.en_cours
            on_click=Callback::new(move |_| ecriture.lancer(async move {
                let c = session_web::client();
                let url = c.examens_sujet_publie_lien(sujet).await?;
                ouvrir_adresse(&c.adresse_signee(&url)).map_err(ent_web_api::ApiError::Conflit)?;
                Ok("Téléchargement lancé.".to_string())
            }))>"Télécharger"</Bouton>
    }
}
