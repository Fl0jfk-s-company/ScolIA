//! Consultation famille / élève (EVA-13, ORI-03) : relevé de la période (**évaluations
//! publiées seulement**), bulletins publiés (PDF), avis du conseil sur les vœux après la
//! publication du bulletin et réponse du responsable. Le personnel autorisé voit la même page.

use ent_types::evaluations::{ReleveEleveDto, VoeuAvisDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::modules::evaluations_externes::points;

use super::bilans_cycle::MesBilansCycle;
use super::bulletins::telecharger_pdf;
use super::modele::{
    composer_demande, libelle_cible_demande, libelle_code, moyenne_fr, nombre_fr, texte_resultat,
    AVIS, CIBLES_DEMANDE,
};
use super::{ChoixPeriode, RACINE};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageEvaluationsEleve() -> impl IntoView {
    let p = use_params_map();
    let id = Memo::new(move |_| {
        p.with(|p| p.get("id"))
            .and_then(|s| Uuid::parse_str(&s).ok())
    });
    view! {
        <Title text="Notes et bulletins"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Notes et bulletins".to_string()
            sous_titre="Évaluations publiées, bulletins et orientation.".to_string()
        />
        <p class="eva-periode"><a href=RACINE>"Évaluations"</a></p>
        {move || match id.get() {
            Some(e) => view! { <Eleve eleve=e/> }.into_any(),
            None => view! { <EtatVide titre="Élève introuvable" message="Adresse invalide."/> }.into_any(),
        }}
    }
}

#[component]
fn Eleve(eleve: Uuid) -> impl IntoView {
    let periodes = LocalResource::new(|| async { session::client().periodes_notes().await });
    let choix = RwSignal::new(String::new());
    view! {
        {move || match periodes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des périodes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <div class="jvs-barre"><ChoixPeriode valeur=choix periodes=l/></div> }.into_any(),
        }}
        {move || Uuid::parse_str(&choix.get()).ok().map(|p| view! { <Releve eleve=eleve periode=p/> })}
        <Bulletins eleve=eleve/>
        <BilansFamille eleve=eleve/>
        <SignatureContrats/>
        <AppelEcole eleve=eleve/>
        <Livret eleve=eleve/>
        <Photos eleve=eleve/>
        <Orientation eleve=eleve/>
        <VenuDAilleurs eleve=eleve/> <AppreciationsDAilleurs eleve=eleve/>
        <MesCompetences eleve=eleve/>
        <MesAttestations eleve=eleve/>
    }
}

/// PBA-192 : contrats d'apprentissage à signer par le titulaire d'un apprenti mineur (masqué s'il n'y en a pas).
#[component]
fn SignatureContrats() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().apprentissage_a_signer().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="carte pile">
                    <h2>"Contrat d'apprentissage à signer"</h2>
                    <ul>
                        {l.into_iter().map(|c| {
                            let id = c.contrat_id;
                            view! {
                                <li>
                                    {format!("{} {}, {} (du {} au {}) ", c.prenom, c.nom, c.diplome_code,
                                        c.debut.format("%d/%m/%Y"), c.fin.format("%d/%m/%Y"))}
                                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().apprentissage_signer(id).await?;
                                            Ok("Accord enregistré avec sa date.".to_string())
                                        });
                                    })>"Je signe en tant que titulaire"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn BilansFamille(eleve: Uuid) -> impl IntoView {
    let droits = use_droits();
    view! { {move || view! { <MesBilansCycle eleve=eleve responsable=droits.get().portail_famille/> }} }
}

/// Compétences positionnées et publiées (socle 22, C6) : dernier niveau par élément ; absente s'il n'y en a pas.
#[component]
fn MesCompetences(eleve: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client().cmpsv_positionnements(eleve, None).await
    });
    view! {
        {move || match liste.get() {
            Some(Ok(mut l)) if !l.is_empty() => {
                l.sort_by(|a, b| a.element_code.cmp(&b.element_code).then(b.date.cmp(&a.date)));
                l.dedup_by_key(|p| p.element_id);
                view! {
                    <section class="ra-section" aria-labelledby="fam-competences">
                        <h2 id="fam-competences" class="vs-section-titre">"Compétences"</h2>
                        <ul class="eva-notes">
                            {l.into_iter().map(|p| {
                                let niveau = p.niveau_libelle.clone().unwrap_or_else(|| "Non évaluable".to_string());
                                view! { <li>{format!("{} : {niveau} (le {})", p.element_libelle, p.date.format("%d/%m/%Y"))}</li> }
                            }).collect_view()}
                        </ul>
                    </section>
                }.into_any()
            }
            _ => ().into_any(),
        }}
    }
}

/// Attestations obtenues (socle 22, C5) : la section n'existe que s'il y en a.
#[component]
fn MesAttestations(eleve: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().att_de_l_eleve(eleve).await });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="fam-attestations">
                    <h2 id="fam-attestations" class="vs-section-titre">"Attestations"</h2>
                    <ul class="eva-notes">
                        {l.into_iter().map(|a| view! { <li>{crate::modules::competences_attestations::modele::ligne(&a)}" "<a href=format!("/web/api/competences/attestations/{}/document", a.id) download>"Document (PDF)"</a></li> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Résultats d'un autre organisme, publiés et comptés (lot V5) : la section n'existe que s'il y en a.
/// V16 : un conservatoire peut rendre une appréciation sans moyenne.
#[component]
fn AppreciationsDAilleurs(eleve: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client()
            .eva5_appreciations_externes_famille(eleve)
            .await
    });
    view! {
        {move || liste.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="ra-section" aria-label="Appréciations d'un autre organisme">
                <ul class="eva-notes">
                    {l.into_iter().map(|a| view! {
                        <li>{format!("{} ({}, {}) : {}", a.matiere_libelle, a.periode_libelle, a.mention, a.appreciation)}</li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn VenuDAilleurs(eleve: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().eva5_externes_famille(eleve).await },
        );
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="fam-ailleurs">
                    <h2 id="fam-ailleurs" class="vs-section-titre">"Évalué par un autre organisme"</h2>
                    <ul class="eva-notes">
                        {l.into_iter().map(|r| {
                            let titre = r.libelle.clone().unwrap_or_else(|| "Résultat".to_string());
                            let quand = r.date_resultat.map(|d| format!(" ({})", d.format("%d/%m/%Y"))).unwrap_or_default();
                            view! { <li>{format!("{} : {titre}{quand} — {}/{}", r.matiere_libelle, points(r.valeur_m), points(r.bareme_m))}</li> }
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Releve(eleve: Uuid, periode: Uuid) -> impl IntoView {
    let releve =
        LocalResource::new(
            move || async move { session::client().releve_eleve(eleve, periode).await },
        );
    view! {
        <section class="ra-section" aria-labelledby="fam-releve">
            <h2 id="fam-releve" class="vs-section-titre">"Relevé de notes"</h2>
            {move || match releve.get() {
                None => view! { <Squelette lignes=5 libelle="Chargement du relevé…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| releve.refetch())/> }.into_any(),
                Some(Ok(r)) => view! { <TableauReleve releve=r/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableauReleve(releve: ReleveEleveDto) -> impl IntoView {
    if releve.matieres.iter().all(|m| m.evaluations.is_empty()) {
        return view! { <EtatVide titre="Aucune note publiée" message="Aucune évaluation publiée sur cette période."/> }.into_any();
    }
    view! {
        <p>{format!("Moyenne générale : {}", moyenne_fr(releve.moyenne_generale))}</p>
        <div class="eva-cadre">
            <table class="ui-tableau">
                <caption class="ui-sr">"Notes publiées par matière"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Matière"</th>
                        <th scope="col">"Évaluations"</th>
                        <th scope="col">"Moyenne"</th>
                        <th scope="col">"Classe"</th>
                    </tr>
                </thead>
                <tbody>
                    {releve.matieres.into_iter().map(|m| view! {
                        <tr>
                            <th scope="row">{m.matiere_libelle.clone()}</th>
                            <td>
                                <ul class="eva-notes">
                                    {m.evaluations.iter().map(|e| {
                                        let v = texte_resultat(&e.statut, e.valeur);
                                        let v = if e.statut == "note" { format!("{v}/{}", nombre_fr(e.sur)) } else { v };
                                        view! {
                                            <li>{format!("{} ({}, coef {}) : {v}", e.titre, e.date_devoir.format("%d/%m"), nombre_fr(e.coef))}</li>
                                        }
                                    }).collect_view()}
                                </ul>
                            </td>
                            <td class="eva-moyenne">{moyenne_fr(m.moyenne)}</td>
                            <td>{moyenne_fr(m.moyenne_classe)}</td>
                        </tr>
                    }).collect_view()}
                </tbody>
            </table>
        </div>
        <p class="texte-attenue">"Absent, dispensé et non noté ne comptent pas dans la moyenne."</p>
    }
    .into_any()
}

#[component]
fn Bulletins(eleve: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().bulletins_eleve(eleve).await });
    let erreur: RwSignal<Option<String>> = RwSignal::new(None);
    view! {
        <section class="ra-section" aria-labelledby="fam-bulletins">
            <h2 id="fam-bulletins" class="vs-section-titre">"Bulletins"</h2>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des bulletins…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun bulletin" message="Aucun bulletin publié pour le moment."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|b| {
                            let bb = b.clone();
                            view! {
                                <li class="jvs-ligne">
                                    <span>{format!("Version {} · {}", b.version, b.publie_le.map(|d| d.format("publié le %d/%m/%Y").to_string()).unwrap_or_else(|| b.statut.clone()))}</span>
                                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| telecharger_pdf(&bb, erreur))>"Télécharger le PDF"</Bouton>
                                    <DemandesBulletin bulletin=b.id ouvert_en_ligne=b.explication_possible/>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }
                .into_any(),
            }}
        </section>
    }
}

/// Livret du premier degré : rien tant qu'aucune période n'est visée (et rien pour un élève du second degré).
#[component]
fn Photos(eleve: Uuid) -> impl IntoView {
    let photos =
        LocalResource::new(
            move || async move { session::client().photos_classe_famille(eleve).await },
        );
    view! {
        {move || match photos.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="fam-photos">
                    <h2 id="fam-photos" class="vs-section-titre">"Photos de la classe"</h2>
                    <p class="texte-attenue">"Réservées aux familles de la classe : merci de ne pas les rediffuser."</p>
                    {l.into_iter().map(|p| {
                        let alt = if p.legende.is_empty() { "Photo de la classe".to_string() } else { p.legende.clone() };
                        view! {
                            <figure>
                                <img src=ent_web_api::lien_photo_classe(p.id, Some(eleve)) alt=alt loading="lazy" style="max-width:100%;height:auto"/>
                                <figcaption>{format!("{} ({})", p.legende, p.publiee_le.format("%d/%m/%Y"))}</figcaption>
                            </figure>
                        }
                    }).collect_view()}
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Appel du premier degré vu par la famille : les trente derniers jours, demi-journée par demi-journée.
/// La section est absente sans appel d'école. Une absence à venir se déclare à la rubrique « Absences ».
#[component]
fn AppelEcole(eleve: Uuid) -> impl IntoView {
    let appels = LocalResource::new(move || async move {
        let au = crate::noyau::temps::aujourdhui();
        let du = au.checked_sub_days(chrono::Days::new(30)).unwrap_or(au);
        session::client().appels_famille_ecole(eleve, du, au).await
    });
    view! {
        {move || match appels.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="fam-appel-ecole">
                    <h2 id="fam-appel-ecole" class="vs-section-titre">"Appel à l'école"</h2>
                    <table class="ui-tableau">
                        <caption class="ui-sr">"Appel des trente derniers jours"</caption>
                        <thead>
                            <tr><th scope="col">"Demi-journée"</th><th scope="col">"Présence"</th></tr>
                        </thead>
                        <tbody>
                            {l.into_iter().map(|a| {
                                let quand = format!("{} {}", a.jour.format("%d/%m"), if a.demi_journee == "matin" { "matin" } else { "après-midi" });
                                let statut = match a.statut.as_str() {
                                    "absent" => "Absent".to_string(),
                                    "retard" => a.heure_arrivee.map_or_else(|| "Retard".to_string(), |h| format!("Retard, arrivé à {}", h.format("%H:%M"))),
                                    _ => "Présent".to_string(),
                                };
                                view! { <tr><th scope="row">{quand}</th><td>{statut}</td></tr> }
                            }).collect_view()}
                        </tbody>
                    </table>
                </section>
            }
            .into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Livret(eleve: Uuid) -> impl IntoView {
    let livret =
        LocalResource::new(move || async move { session::client().livret_famille(eleve).await });
    view! {
        {move || match livret.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="fam-livret">
                    <h2 id="fam-livret" class="vs-section-titre">"Livret scolaire"</h2>
                    <p><a href=ent_web_api::lien_livret_famille_pdf(eleve) target="_blank" rel="external noopener noreferrer">"Livret complet, PDF (nouvel onglet)"</a></p>
                    {l.into_iter().map(|p| view! {
                        <div class="eva-cadre">
                            <table class="ui-tableau">
                                <caption>{format!("{} · {} (validé le {})", p.periode, p.annee, p.vise_le.format("%d/%m/%Y"))}</caption>
                                <thead>
                                    <tr><th scope="col">"Domaine"</th><th scope="col">"Acquis"</th></tr>
                                </thead>
                                <tbody>
                                    {p.domaines.into_iter().map(|d| view! {
                                        <tr><th scope="row">{d.domaine}</th><td>{d.maitrise}</td></tr>
                                    }).collect_view()}
                                </tbody>
                            </table>
                        </div>
                        {p.appreciation.map(|a| view! { <p>{a}</p> })}
                    }).collect_view()}
                </section>
            }
            .into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Orientation(eleve: Uuid) -> impl IntoView {
    let voeux =
        LocalResource::new(move || async move { session::client().orientation_eleve(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| voeux.refetch()));
    let droits = use_droits();
    view! {
        {move || match voeux.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="fam-orientation">
                    <h2 id="fam-orientation" class="vs-section-titre">"Orientation"</h2>
                    <RetourEcriture ecriture=ecriture/>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|v| view! { <LigneVoeu voeu=v responsable=droits.get_untracked().portail_famille ecriture=ecriture/> }).collect_view()}
                    </ul>
                </section>
            }
            .into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn LigneVoeu(voeu: VoeuAvisDto, responsable: bool, ecriture: Ecriture) -> impl IntoView {
    let repondre = move |reponse: &'static str| {
        let id = voeu.avis_id;
        Callback::new(move |_| {
            if let Some(id) = id {
                ecriture.lancer(async move {
                    session::client().repondre_avis(id, reponse).await?;
                    Ok("Réponse transmise à l'établissement.".into())
                });
            }
        })
    };
    let avis = voeu.avis.clone();
    view! {
        <li class="jvs-ligne jvs-ligne--bloc">
            <span>{format!("Vœu {} : {}", voeu.rang, voeu.filiere_libelle)}</span>
            {match avis {
                None => view! { <span class="texte-attenue">"Avis du conseil non encore communiqué."</span> }.into_any(),
                Some(a) => view! {
                    <span>
                        <Badge libelle=format!("Avis : {}", libelle_code(&AVIS, Some(&a))) ton=TonEtat::Info/>
                        {(!voeu.motivation.is_empty()).then(|| format!(" {}", voeu.motivation))}
                    </span>
                }
                .into_any(),
            }}
            {voeu.reponse_famille.clone().map(|r| view! { <Badge libelle=format!("Votre réponse : {r}") ton=TonEtat::Ok/> })}
            {(responsable && voeu.avis.is_some() && voeu.reponse_famille.is_none()).then(|| view! {
                <span class="eva-actions">
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=repondre("accord")>"Accord"</Bouton>
                    <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours on_click=repondre("desaccord")>"Désaccord"</Bouton>
                </span>
            })}
        </li>
    }
}

/// Demandes d'explication sur un bulletin publié : la liste de ses propres demandes avec les réponses, et le formulaire.
/// Le serveur n'accepte que la famille ou l'élève qui peut lire le bulletin ; le message ne doit contenir aucune
/// information de santé.
#[component]
fn DemandesBulletin(bulletin: Uuid, ouvert_en_ligne: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().demandes_bulletin(bulletin).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvert = RwSignal::new(false);
    let cible = RwSignal::new(CIBLES_DEMANDE[0].0.to_string());
    let matiere = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let erreur_saisie: RwSignal<Option<String>> = RwSignal::new(None);
    let options: Vec<(String, String)> = CIBLES_DEMANDE
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let envoyer = Callback::new(move |_| {
        match composer_demande(
            &cible.get_untracked(),
            &matiere.get_untracked(),
            &message.get_untracked(),
        ) {
            Ok(saisie) => {
                erreur_saisie.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .demander_explication(bulletin, &saisie)
                        .await?;
                    message.set(String::new());
                    matiere.set(String::new());
                    ouvert.set(false);
                    Ok("Votre demande est envoyée.".to_string())
                });
            }
            Err(m) => erreur_saisie.set(Some(m)),
        }
    });
    view! {
        <div class="texte-attenue">
            {move || match liste.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul>
                        {l.into_iter().map(|d| view! {
                            <li>
                                {format!("{} : {}", libelle_cible_demande(&d.cible), d.message)}
                                {d.reponse.map(|r| view! { <p>{format!("Réponse : {r}")}</p> })}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
                _ => ().into_any(),
            }}
            {ouvert_en_ligne.then(|| view! {
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Demander une explication"</Bouton>
            })}
            {move || ouvert.get().then(|| view! {
                <div>
                    <Selection id=format!("dem-cible-{bulletin}") libelle="Sur quoi porte votre question ?" valeur=cible options=options.clone()/>
                    <ZoneTexte id=format!("dem-matiere-{bulletin}") libelle="Matière (facultatif)" valeur=matiere/>
                    <ZoneTexte id=format!("dem-message-{bulletin}") libelle="Votre question" valeur=message requis=true
                        aide="N'écrivez aucune information de santé. Le professeur principal ou la direction vous répond."
                        erreur=Signal::derive(move || erreur_saisie.get())/>
                    <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=envoyer>"Envoyer la demande"</Bouton>
                </div>
            })}
            <RetourEcriture ecriture=ecriture/>
        </div>
    }
}
