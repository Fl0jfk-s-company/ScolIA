//! Parcoursup (OR7) : avancement des fiches Avenir et figeage, puis dossier d'un élève (vœux, fiche, avis du chef d'établissement).
//! Le serveur contrôle les droits et les termes interdits de la fiche ; l'écran affiche les alertes qu'il renvoie.

use ent_web_api::{
    AvisOri, AvisSuggereOri, FicheOri, SourceFicheOri, ValeurAvisOri, ValeurFicheOri, VoeuPsupOri,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::choix::{ChoixEleve, ChoixPersonnel};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle_etat_fiche(e: &str) -> &'static str {
    match e {
        "validee" => "Validée",
        "reportee" => "Reportée",
        "figee" => "Figée",
        _ => "Brouillon",
    }
}

fn ton_fiche(e: &str) -> TonEtat {
    match e {
        "validee" | "figee" => TonEtat::Ok,
        "reportee" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

fn libelle_formation(t: &str) -> &'static str {
    match t {
        "licence" => "Licence",
        "but" => "BUT",
        "bts" => "BTS",
        "cpge" => "CPGE",
        "ecole" => "École",
        "apprentissage" => "Apprentissage",
        _ => "Autre",
    }
}

#[component]
pub fn Parcoursup() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Avancement/>
        <section class="fgc-section" aria-labelledby="ori-psup-eleve">
            <h2 id="ori-psup-eleve" class="vs-section-titre">"Dossier Parcoursup d'un élève"</h2>
            <ChoixEleve id="ori-psup-choix".to_string() choisi=eleve/>
            {move || eleve.get().map(|(id, nom)| view! {
                <h3>{nom}</h3>
                <Voeux eleve=id/>
                <Fiche eleve=id/>
                <Avis eleve=id/>
            })}
        </section>
    }
}

#[component]
fn Avancement() -> impl IntoView {
    let av = LocalResource::new(|| async { session::client().psup_avancement().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| av.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-psup-av">
            <h2 id="ori-psup-av" class="vs-section-titre">"Avancement des fiches Avenir"</h2>
            {move || match av.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| av.refetch())/> }.into_any(),
                Some(Ok(a)) => view! {
                    <p>
                        <Badge libelle=format!("{} brouillon(s)", a.brouillons) ton=TonEtat::Neutre/> " "
                        <Badge libelle=format!("{} validée(s)", a.validees) ton=TonEtat::Ok/> " "
                        <Badge libelle=format!("{} reportée(s)", a.reportees) ton=TonEtat::Avertissement/> " "
                        <Badge libelle=format!("{} figée(s)", a.figees) ton=TonEtat::Ok/>
                    </p>
                    {if a.lignes.is_empty() {
                        view! { <EtatVide titre="Aucune fiche" message="Aucun élève de votre périmètre n'a de fiche Avenir."/> }.into_any()
                    } else {
                        view! {
                            <details>
                                <summary>"Détail par élève"</summary>
                                <ul>
                                    {a.lignes.into_iter().map(|l| view! {
                                        <li>
                                            <strong>{l.nom} " " {l.prenom}</strong> " "
                                            <Badge libelle=libelle_etat_fiche(&l.etat) ton=ton_fiche(&l.etat)/> " "
                                            {l.champs_remplis} "/" {l.champs_total} " champ(s)"
                                            {l.a_reporter_de_nouveau.then_some(" — à reporter de nouveau")}
                                        </li>
                                    }).collect_view()}
                                </ul>
                            </details>
                        }.into_any()
                    }}
                }.into_any(),
            }}
            <Alerte niveau=Niveau::Avertissement titre="Le figeage est définitif : les fiches validées ou reportées ne peuvent plus être modifiées sans correction motivée. Les brouillons restants ne sont pas figés."/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let r = session::client().psup_figer().await?;
                        Ok(format!("{} fiche(s) figée(s), {} brouillon(s) restant(s).", r.figees, r.brouillons_restants))
                    });
                })>"Figer les fiches"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Voeux(eleve: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().psup_voeux(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h4>"Vœux"</h4>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun vœu" message="Aucun vœu Parcoursup déclaré."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|v| view! { <LigneVoeu v=v ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn LigneVoeu(v: VoeuPsupOri, ecriture: Ecriture) -> impl IntoView {
    let id = v.id;
    view! {
        <p>
            <Badge libelle=libelle_formation(&v.type_formation) ton=TonEtat::Neutre/> " "
            <strong>{v.formation_libelle.clone()}</strong>
            {v.etablissement_libelle.clone().map(|e| view! { " — " {e} })}
            " "
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().psup_voeu_retirer(id).await?;
                    Ok("Vœu retiré.".to_string())
                });
            })>"Retirer"</Bouton>
        </p>
    }
}

#[component]
fn Fiche(eleve: Uuid) -> impl IntoView {
    let fiche =
        LocalResource::new(move || async move { session::client().psup_fiche(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| fiche.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h4>"Fiche Avenir"</h4>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
            Some(Ok(None)) => view! { <EtatVide titre="Pas de fiche" message="Aucune fiche Avenir n'est ouverte pour cet élève."/> }.into_any(),
            Some(Ok(Some(f))) => view! { <CorpsFiche f=f eleve=eleve ecriture=ecriture/> }.into_any(),
        }}
        <Sources eleve=eleve/>
        <Demandes eleve=eleve/>
        <Delegation eleve=eleve/>
    }
}

/// Appréciations validées de l'année, à reprendre par le rédacteur ; chacune dit d'où elle vient. Ce qu'il en a fait
/// est retenu, et un texte modifié depuis est signalé.
#[component]
fn Sources(eleve: Uuid) -> impl IntoView {
    let sources =
        LocalResource::new(
            move || async move { session::client().psup_fiche_sources(eleve).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| sources.refetch()));
    view! {
        <details>
            <summary>"Appréciations de l'année à reprendre"</summary>
            <RetourEcriture ecriture=ecriture/>
            {move || match sources.get() {
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune appréciation validée."</p> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.into_iter().map(|a| view! { <Source a=a eleve=eleve ecriture=ecriture/> }).collect_view()}</ul> }.into_any(),
                _ => ().into_any(),
            }}
        </details>
    }
}

#[component]
fn Source(a: SourceFicheOri, eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let choisir = move |choix: Option<&'static str>| {
        Callback::new(move |_| {
            ecriture.lancer(async move {
                session::client()
                    .psup_fiche_source_choisir(eleve, id, choix)
                    .await?;
                Ok("Choix retenu.".to_string())
            });
        })
    };
    let ecartee = a.choix.as_deref() == Some("ecartee");
    view! {
        <li>
            <strong>{a.periode}</strong> " — " {a.matiere.unwrap_or_else(|| "appréciation générale".to_string())} " "
            {a.choix.as_deref().map(|c| view! { <Badge libelle=if c == "reprise" { "Reprise" } else { "Écartée" } ton=if c == "reprise" { TonEtat::Ok } else { TonEtat::Neutre }/> })}
            {a.texte_vu.map(|avant| view! {
                <Alerte niveau=Niveau::Avertissement titre="Ce texte a changé depuis votre choix."/>
                <p class="texte-attenue">"Avant : " {avant}</p>
            })}
            {(!ecartee).then(|| view! { <p>{a.texte.clone()}</p> })}
            {(!a.alertes.is_empty() && !ecartee).then(|| view! { <Alerte niveau=Niveau::Avertissement titre=format!("À ne pas recopier tel quel : {}", a.alertes.join(", "))/> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=choisir(Some("reprise"))>"Marquer reprise"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=choisir(Some("ecartee"))>"Écarter"</Bouton>
                {a.choix.is_some().then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=choisir(None)>"Annuler le choix"</Bouton> })}
            </div>
        </li>
    }
}

/// Demandes de correction de l'élève, avec réponse.
#[component]
fn Demandes(eleve: Uuid) -> impl IntoView {
    let demandes =
        LocalResource::new(
            move || async move { session::client().psup_corrections(Some(eleve)).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| demandes.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match demandes.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <h5>"Demandes de correction de l'élève"</h5>
                {l.into_iter().map(|d| {
                    let id = d.id;
                    let reponse = RwSignal::new(String::new());
                    match d.reponse {
                        Some(r) => view! { <p>{d.texte} " — répondu : " {r}</p> }.into_any(),
                        None => view! {
                            <p>{d.texte}</p>
                            <ZoneTexte id=format!("ori-psup-rep-{id}") libelle="Réponse" valeur=reponse/>
                            <div class="fgc-actions">
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    let r = reponse.get_untracked().trim().to_string();
                                    if r.is_empty() {
                                        return;
                                    }
                                    ecriture.lancer(async move {
                                        session::client().psup_correction_repondre(id, &r).await?;
                                        Ok("Réponse envoyée.".to_string())
                                    });
                                })>"Répondre"</Bouton>
                            </div>
                        }.into_any(),
                    }
                }).collect_view()}
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Direction : confier la rédaction à un autre agent, et voir qui a ouvert la fiche. Un refus du serveur reste silencieux.
#[component]
fn Delegation(eleve: Uuid) -> impl IntoView {
    let delegations =
        LocalResource::new(move || async move { session::client().psup_delegations(eleve).await });
    let lectures =
        LocalResource::new(move || async move { session::client().psup_lectures(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| delegations.refetch()));
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    view! {
        {move || match delegations.get() {
            Some(Ok(l)) => view! {
                <details>
                    <summary>"Délégation et lectures de la fiche"</summary>
                    <RetourEcriture ecriture=ecriture/>
                    <ul>{l.into_iter().map(|d| {
                        let id = d.id;
                        view! {
                            <li>
                                "Confiée à " {d.delegue} " "
                                <Bouton variante=Variante::Discret desactive=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().psup_delegation_retirer(id).await?;
                                    Ok("Délégation retirée.".to_string())
                                }))>"Retirer"</Bouton>
                            </li>
                        }
                    }).collect_view()}</ul>
                    <ChoixPersonnel id=format!("ori-psup-deleg-{eleve}") choisi=choisi/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let Some((u, _)) = choisi.get_untracked() else {
                                ecriture.erreur.set(Some("Choisissez la personne.".to_string()));
                                return;
                            };
                            ecriture.lancer(async move {
                                session::client().psup_deleguer(eleve, u).await?;
                                Ok("Rédaction confiée.".to_string())
                            });
                        })>"Confier la rédaction"</Bouton>
                    </div>
                    <h5>"Lectures"</h5>
                    {move || match lectures.get() {
                        Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Personne n'a encore ouvert la fiche."</p> }.into_any(),
                        Some(Ok(l)) => view! { <ul>{l.into_iter().map(|x| view! {
                            <li>{x.lecteur} " — " {x.dernier_le.format("%d/%m/%Y").to_string()} " (" {x.nombre} " fois ce jour-là)"</li>
                        }).collect_view()}</ul> }.into_any(),
                        _ => ().into_any(),
                    }}
                </details>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn CorpsFiche(f: FicheOri, eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let modifiable = matches!(f.etat.as_str(), "brouillon");
    let motif = RwSignal::new(String::new());
    view! {
        <p>
            <Badge libelle=libelle_etat_fiche(&f.etat) ton=ton_fiche(&f.etat)/>
            {f.a_reporter_de_nouveau.then(|| view! { " " <Badge libelle="À reporter de nouveau" ton=TonEtat::Avertissement/> })}
            {f.motif_correction.clone().map(|m| view! { " Correction : " {m} })}
        </p>
        {f.valeurs.into_iter().map(|v| view! { <Champ v=v eleve=eleve modifiable=modifiable ecriture=ecriture/> }).collect_view()}
        <div class="fgc-actions">
            {modifiable.then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().psup_fiche_valider(eleve).await?;
                        Ok("Fiche validée.".to_string())
                    });
                })>"Valider la fiche"</Bouton>
                " "
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().psup_fiche_reporter(eleve).await?;
                        Ok("Fiche reportée.".to_string())
                    });
                })>"Reporter la fiche"</Bouton>
            })}
        </div>
        {(!modifiable).then(|| view! {
            <details>
                <summary>"Corriger la fiche"</summary>
                <ZoneTexte id=format!("ori-psup-{eleve}-motif") libelle="Motif de la correction" valeur=motif/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let m = motif.get_untracked().trim().to_string();
                        if m.is_empty() { return }
                        ecriture.lancer(async move {
                            session::client().psup_fiche_corriger(eleve, &m).await?;
                            Ok("Fiche rouverte pour correction.".to_string())
                        });
                    })>"Rouvrir"</Bouton>
                </div>
            </details>
        })}
    }
}

#[component]
fn Champ(v: ValeurFicheOri, eleve: Uuid, modifiable: bool, ecriture: Ecriture) -> impl IntoView {
    let champ = v.champ_id;
    let texte = RwSignal::new(v.texte.clone().unwrap_or_default());
    let libelle = format!("{} ({} caractères au plus)", v.libelle, v.longueur_max);
    view! {
        <ZoneTexte id=format!("ori-psup-{eleve}-{champ}") libelle=libelle valeur=texte desactive=!modifiable/>
        {(!v.alertes.is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre=format!("À reprendre : {}", v.alertes.join(", "))/>
        })}
        {modifiable.then(|| view! {
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let t = texte.get_untracked();
                    ecriture.lancer(async move {
                        session::client().psup_fiche_saisir(eleve, champ, &t).await?;
                        Ok("Champ enregistré.".to_string())
                    });
                })>"Enregistrer ce champ"</Bouton>
            </div>
        })}
    }
}

#[component]
fn Avis(eleve: Uuid) -> impl IntoView {
    let avis = LocalResource::new(move || async move { session::client().psup_avis(eleve).await });
    let voeux =
        LocalResource::new(move || async move { session::client().psup_voeux(eleve).await });
    let valeurs = LocalResource::new(|| async { session::client().psup_avis_valeurs().await });
    let suggestion =
        LocalResource::new(
            move || async move { session::client().psup_avis_suggestion(eleve).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| avis.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h4>"Avis du chef d'établissement"</h4>
        {move || match avis.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| avis.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun avis" message="Aucun avis n'a été proposé pour les vœux de cet élève."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|a| view! { <LigneAvis a=a ecriture=ecriture/> }).collect_view().into_any(),
        }}
        {move || match (voeux.get(), valeurs.get(), suggestion.get()) {
            (Some(Ok(v)), Some(Ok(a)), Some(s)) if !v.is_empty() && !a.is_empty() => view! { <Proposition voeux=v valeurs=a suggestion=s.ok().flatten() ecriture=ecriture/> }.into_any(),
            _ => ().into_any(),
        }}
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let r = session::client().psup_avis_lot().await?;
                    Ok(format!("{} avis validé(s) ; {} à relire un à un.", r.valides, r.a_relire.len()))
                });
            })>"Valider en lot les avis proposés"</Bouton>
        </div>
    }
}

#[component]
fn LigneAvis(a: AvisOri, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let relu = RwSignal::new(false);
    let en_attente = a.etat != "valide";
    view! {
        <p>
            <strong>{a.formation_libelle.clone()}</strong> " : " {a.avis_libelle.clone()} " "
            <Badge libelle=if en_attente { "À valider" } else { "Validé" } ton=if en_attente { TonEtat::Neutre } else { TonEtat::Ok }/>
        </p>
        {(en_attente && a.exige_relecture).then(|| view! {
            <Case id=format!("ori-psup-relu-{id}") libelle="J'ai relu cet avis" coche=relu/>
        })}
        {en_attente.then(|| view! {
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let r = relu.get_untracked();
                    ecriture.lancer(async move {
                        session::client().psup_avis_valider(id, r).await?;
                        Ok("Avis validé.".to_string())
                    });
                })>"Valider l'avis"</Bouton>
            </div>
        })}
    }
}

#[component]
fn Proposition(
    voeux: Vec<VoeuPsupOri>,
    valeurs: Vec<ValeurAvisOri>,
    suggestion: Option<AvisSuggereOri>,
    ecriture: Ecriture,
) -> impl IntoView {
    let voeu = RwSignal::new(String::new());
    // Pré-rempli depuis le conseil de classe ; reste modifiable, et rien ne part sans « Proposer ».
    let valeur = RwSignal::new(
        suggestion
            .as_ref()
            .and_then(|s| s.valeur_id)
            .map(|v| v.to_string())
            .unwrap_or_default(),
    );
    let o_voeux: Vec<(String, String)> = voeux
        .iter()
        .map(|v| (v.id.to_string(), v.formation_libelle.clone()))
        .collect();
    let o_valeurs: Vec<(String, String)> = valeurs
        .iter()
        .map(|v| (v.id.to_string(), v.libelle.clone()))
        .collect();
    view! {
        <details>
            <summary>"Proposer un avis"</summary>
            {suggestion.map(|s| view! { <p class="texte-attenue">"Conseil de classe du " {s.conseil_du} " : " {s.texte_conseil}</p> })}
            <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                let (Ok(v), Ok(a)) = (voeu.get_untracked().parse::<Uuid>(), valeur.get_untracked().parse::<Uuid>()) else { return };
                ecriture.lancer(async move {
                    session::client().psup_avis_proposer(v, a).await?;
                    Ok("Avis proposé.".to_string())
                });
            }>
                <Selection id="ori-psup-avis-voeu" libelle="Vœu" valeur=voeu options=o_voeux/>
                <Selection id="ori-psup-avis-valeur" libelle="Avis" valeur=valeur options=o_valeurs/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Proposer"</Bouton>
                </div>
            </form>
        </details>
    }
}
