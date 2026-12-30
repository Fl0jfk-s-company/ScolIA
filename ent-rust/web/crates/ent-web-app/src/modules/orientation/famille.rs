//! « Mon orientation » (`/web/mon-orientation`) : l'élève et la famille suivent la rencontre obligatoire, les entretiens et
//! le carnet. La famille répond à la date proposée et demande un entretien ; l'élève écrit son carnet. Le serveur juge
//! chaque appel ; les points abordés en entretien ne leur sont jamais envoyés (R-OR20).

use ent_web_api::{EntretienOri, RencontreOri};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::gestes::{Admission, Affectation, Consentements, ReorientationDemande};
use super::modele::{
    libelle_etat_entretien, libelle_etat_rencontre, libelle_nature_carnet,
    libelle_visibilite_carnet, plage_fr,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageMonOrientation() -> impl IntoView {
    let ctx = session::use_session();
    view! {
        <Title text="Mon orientation"/>
        <EnTetePage
            surtitre="Orientation".to_string()
            titre="Mon orientation".to_string()
            sous_titre="Rencontre obligatoire, entretiens et carnet.".to_string()
        />
        {move || match ctx.securite.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(m) if m.role == "parent" => view! { <Enfants/> }.into_any(),
            Some(m) => match m.eleve_id {
                Some(id) => view! { <Dossier eleve=id famille=false/>
                    <ReorientationDemande eleve=id/>
                    <details><summary>"Après le bac, après l'établissement"</summary><Admission/> <Consentements/></details>
                }.into_any(),
                None => view! { <EtatVide titre="Rien à afficher" message="Aucun dossier d'élève n'est rattaché à ce compte."/> }.into_any(),
            },
        }}
    }
}

#[component]
fn Enfants() -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun enfant rattaché" message="Aucun élève n'est rattaché à votre compte."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|e| view! {
                <section class="fgc-section">
                    <h2 class="vs-section-titre">{format!("{} {}", e.prenom, e.nom)}</h2>
                    <Dossier eleve=e.id famille=true/>
                    <Affectation eleve=e.id famille=true/>
                    <ReorientationDemande eleve=e.id/>
                </section>
            }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Dossier(eleve: Uuid, famille: bool) -> impl IntoView {
    let rencontres =
        LocalResource::new(
            move || async move { session::client().ori_rencontres_eleve(eleve).await },
        );
    let entretiens =
        LocalResource::new(
            move || async move { session::client().ori_entretiens_eleve(eleve).await },
        );
    let carnet = LocalResource::new(move || async move {
        if famille {
            session::client().ori_carnet(eleve).await
        } else {
            session::client().ori_mon_carnet().await
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        rencontres.refetch();
        entretiens.refetch();
        carnet.refetch();
    }));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Activites eleve=eleve famille=famille/>
        <h3 class="vs-sous-titre">"Rencontre obligatoire"</h3>
        {move || match rencontres.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| rencontres.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune rencontre prévue."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|r| view! { <Rencontre r=r famille=famille ecriture=ecriture/> }).collect_view().into_any(),
        }}
        <h3 class="vs-sous-titre">"Entretiens d'orientation"</h3>
        {move || match entretiens.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| entretiens.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun entretien."</p> }.into_any(),
            Some(Ok(l)) => view! { <ul class="voy-liste voy-liste--simple">{l.into_iter().map(|e| view! { <Entretien e=e/> }).collect_view()}</ul> }.into_any(),
        }}
        {famille.then(|| view! { <DemandeEntretien eleve=eleve ecriture=ecriture/> })}
        <h3 class="vs-sous-titre">{if famille { "Carnet (parties partagées avec vous)" } else { "Mon carnet" }}</h3>
        {move || match carnet.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| carnet.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune entrée."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|e| view! {
                <details>
                    <summary>
                        <strong>{e.titre.clone()}</strong> " (" {libelle_nature_carnet(&e.nature)} ", "
                        {libelle_visibilite_carnet(&e.visibilite)} ")"
                    </summary>
                    {e.contenu.clone().map(|c| view! { <p>{c}</p> })}
                    {e.commentaires.iter().map(|c| view! { <p><em>{c.texte.clone()}</em></p> }).collect_view()}
                    {(!famille).then(|| view! { <GestesEntree e=e.clone() ecriture=ecriture/> })}
                </details>
            }).collect_view().into_any(),
        }}
        {(!famille).then(|| view! {
            <NouvelleEntree ecriture=ecriture/>
            <p><a href="/web/api/orientation/carnet/export" download="carnet-orientation.json">"Télécharger mon carnet"</a></p>
            <p><a href="/web/suivi/parler">"Demander un entretien avec la psychologue"</a></p>
        })}
        <Parcoursup eleve=eleve famille=famille/>
    }
}

/// Parcoursup : l'élève déclare s'il le souhaite ses vœux à l'équipe ; la fiche Avenir et les avis du chef s'affichent à partir de la
/// date nationale (le serveur ne les envoie pas avant).
#[component]
fn Parcoursup(eleve: Uuid, famille: bool) -> impl IntoView {
    let voeux =
        LocalResource::new(move || async move { session::client().psup_voeux(eleve).await });
    let fiche =
        LocalResource::new(move || async move { session::client().psup_fiche(eleve).await });
    let avis = LocalResource::new(move || async move { session::client().psup_avis(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| voeux.refetch()));
    let type_formation = RwSignal::new("licence".to_string());
    let formation = RwSignal::new(String::new());
    let etablissement = RwSignal::new(String::new());
    let types: Vec<(String, String)> = [
        ("licence", "Licence"),
        ("but", "BUT"),
        ("bts", "BTS"),
        ("cpge", "Prépa"),
        ("ecole", "École"),
        ("apprentissage", "Apprentissage"),
        ("autre", "Autre"),
    ]
    .iter()
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .collect();
    view! {
        <details>
            <summary>"Parcoursup"</summary>
            <RetourEcriture ecriture=ecriture/>
            {move || match voeux.get() {
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun vœu déclaré (la déclaration est facultative)."</p> }.into_any(),
                Some(Ok(l)) => view! { <ul class="voy-liste voy-liste--simple">{l.into_iter().map(|v| {
                    let id = v.id;
                    view! {
                        <li>
                            <strong>{v.formation_libelle}</strong>
                            {v.etablissement_libelle.map(|e| format!(" ({e})"))}
                            {(!famille).then(|| view! {
                                " "
                                <Bouton variante=Variante::Discret desactive=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().psup_voeu_retirer(id).await?;
                                    Ok("Vœu retiré.".to_string())
                                }))>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}</ul> }.into_any(),
                // Parcoursup ne concerne que les élèves du supérieur à venir : un refus reste silencieux.
                _ => ().into_any(),
            }}
            {move || match fiche.get() {
                Some(Ok(Some(f))) => view! {
                    <h4>"Fiche Avenir"</h4>
                    <dl>{f.valeurs.into_iter().map(|v| view! { <dt>{v.libelle}</dt><dd>{v.texte.unwrap_or_default()}</dd> }).collect_view()}</dl>
                    {(!famille).then(|| view! { <CorrectionFiche/> })}
                }.into_any(),
                _ => ().into_any(),
            }}
            {move || match avis.get() {
                Some(Ok(l)) if !l.is_empty() => view! { <ul>{l.into_iter().map(|a| view! {
                    <li>{a.formation_libelle} " : avis du chef d'établissement « " {a.avis_libelle} " »"</li>
                }).collect_view()}</ul> }.into_any(),
                _ => ().into_any(),
            }}
            {(!famille).then(|| view! {
                <Selection id=format!("ori-psup-type-{eleve}") libelle="Type de formation" valeur=type_formation options=types/>
                <ChampTexte id=format!("ori-psup-form-{eleve}") libelle="Formation" valeur=formation/>
                <ChampTexte id=format!("ori-psup-etab-{eleve}") libelle="Établissement (facultatif)" valeur=etablissement/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let f = formation.get_untracked().trim().to_string();
                        if f.is_empty() {
                            ecriture.erreur.set(Some("Indiquez la formation.".to_string()));
                            return;
                        }
                        let t = type_formation.get_untracked();
                        let e = etablissement.get_untracked().trim().to_string();
                        ecriture.lancer(async move {
                            session::client().psup_voeu_declarer(&t, &f, (!e.is_empty()).then_some(e.as_str())).await?;
                            formation.set(String::new());
                            etablissement.set(String::new());
                            Ok("Vœu déclaré à l'équipe.".to_string())
                        });
                    })>"Déclarer ce vœu"</Bouton>
                </div>
            })}
        </details>
    }
}

/// Les activités d'orientation : l'élève s'y inscrit, sa famille les consulte.
#[component]
fn Activites(eleve: Uuid, famille: bool) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().ori_activites_eleve(eleve).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h3 class="vs-sous-titre">"Activités d'orientation"</h3>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune activité pour le moment."</p> }.into_any(),
            Some(Ok(l)) => view! { <ul class="voy-liste voy-liste--simple">{l.into_iter().map(|a| {
                let id = a.id;
                let inscrit = a.inscription.is_some();
                let etat = match (a.presence.as_deref(), a.inscription.as_deref()) {
                    (Some("present"), _) => "présent",
                    (Some("absent"), _) => "absent",
                    (Some("excuse"), _) => "excusé",
                    (_, Some("attente")) => "sur liste d'attente",
                    (_, Some("imposee")) => "attendu",
                    (_, Some(_)) => "inscrit",
                    _ if a.complet => "complet, liste d'attente ouverte",
                    _ => "",
                };
                let agir = !famille && a.volontaires && a.ouverte;
                view! {
                    <li>
                        <strong>{a.titre.clone()}</strong> " " {plage_fr(a.debut, a.fin)}
                        {a.lieu.clone().map(|l| format!(", {l}"))}
                        {(!etat.is_empty()).then(|| format!(" ({etat})"))}
                        {a.description.clone().map(|d| view! { <p>{d}</p> })}
                        {agir.then(|| view! {
                            <Bouton variante=Variante::Secondaire desactive=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().ori_m_inscrire(eleve, id, !inscrit).await.map(|()| {
                                    if inscrit { "Inscription annulée." } else { "Inscription enregistrée." }.to_string()
                                })
                            }))>{if inscrit { "Me désinscrire" } else { "M'inscrire" }}</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}</ul> }.into_any(),
        }}
    }
}

/// Modifier ou supprimer une entrée de son carnet.
#[component]
fn GestesEntree(e: ent_web_api::EntreeCarnetOri, ecriture: Ecriture) -> impl IntoView {
    let (id, titre, visibilite, version) = (e.id, e.titre.clone(), e.visibilite.clone(), e.version);
    let contenu = RwSignal::new(e.contenu.clone().unwrap_or_default());
    let confirmer = RwSignal::new(false);
    let enregistrer = move |_| {
        let (t, v, c) = (titre.clone(), visibilite.clone(), contenu.get_untracked());
        ecriture.lancer(async move {
            let c = c.trim().to_string();
            session::client()
                .ori_carnet_modifier(id, &t, (!c.is_empty()).then_some(c.as_str()), &v, version)
                .await
                .map(|()| "Entrée modifiée.".to_string())
        });
    };
    view! {
        <ZoneTexte id=format!("ori-carnet-{id}") libelle="Texte" valeur=contenu/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| confirmer.set(true))>"Supprimer"</Bouton>
        <Confirmation ouvert=confirmer id=format!("ori-suppr-{id}") titre="Supprimer l'entrée"
            message="Elle ne sera plus visible dans votre carnet."
            libelle_confirmer="Supprimer" on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                session::client().ori_carnet_supprimer(id).await.map(|()| "Entrée supprimée.".to_string())
            }))/>
    }
}

#[component]
fn Rencontre(r: RencontreOri, famille: bool, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let motif = RwSignal::new(String::new());
    let repondre = famille && r.etat == "proposee";
    let champ = format!("ori-renc-{id}");
    view! {
        <p>
            <Badge libelle=libelle_etat_rencontre(&r.etat) ton=TonEtat::Neutre/> " "
            {r.prevue_le.map(|d| plage_fr(d, d))}
            {r.motif.clone().map(|m| view! { " — " {m} })}
        </p>
        {repondre.then(|| view! {
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().ori_rencontre_repondre(id, true, None).await?;
                        Ok("Date confirmée.".to_string())
                    });
                })>"Accepter la date"</Bouton>
            </div>
            <ChampTexte id=champ libelle="Si la date ne convient pas, pourquoi ?" valeur=motif/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = motif.get_untracked().trim().to_string();
                    if m.is_empty() {
                        ecriture.erreur.set(Some("Indiquez un motif pour décliner.".to_string()));
                        return;
                    }
                    ecriture.lancer(async move {
                        session::client().ori_rencontre_repondre(id, false, Some(&m)).await?;
                        Ok("Réponse envoyée.".to_string())
                    });
                })>"Décliner"</Bouton>
            </div>
        })}
    }
}

#[component]
fn Entretien(e: EntretienOri) -> impl IntoView {
    let suites = e.suites_convenues.clone().filter(|_| e.suites_publiees);
    view! {
        <li class="voy-ligne">
            <strong>{e.motif.clone()}</strong>
            <Badge libelle=libelle_etat_entretien(&e.etat) ton=TonEtat::Neutre/>
            {e.prevu_le.map(|d| view! { <span>{plage_fr(d, d)}</span> })}
            {e.lieu.clone().map(|l| view! { <span>{l}</span> })}
            {suites.map(|s| view! { <span>"Suites convenues : " {s}</span> })}
        </li>
    }
}

#[component]
fn DemandeEntretien(eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Demander un entretien"</summary>
            <ChampTexte id=format!("ori-dem-{eleve}") libelle="Motif de la demande" valeur=motif requis=true/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = motif.get_untracked().trim().to_string();
                    if m.is_empty() {
                        ecriture.erreur.set(Some("Le motif est obligatoire.".to_string()));
                        return;
                    }
                    ecriture.lancer(async move {
                        session::client().ori_entretien_demander(eleve, &m).await?;
                        Ok("Demande envoyée.".to_string())
                    });
                })>"Envoyer la demande"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn NouvelleEntree(ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("reflexion".to_string());
    let visibilite = RwSignal::new("partagee_equipe".to_string());
    let titre = RwSignal::new(String::new());
    let contenu = RwSignal::new(String::new());
    let natures = ["reflexion", "interet", "retour_activite"]
        .map(|c| (c.to_string(), libelle_nature_carnet(c).to_string()))
        .to_vec();
    let visibilites = ["privee", "partagee_equipe", "partagee_famille"]
        .map(|c| (c.to_string(), libelle_visibilite_carnet(c).to_string()))
        .to_vec();
    view! {
        <details>
            <summary>"Écrire dans mon carnet"</summary>
            <Selection id="ori-carnet-nature" libelle="Nature" valeur=nature options=natures/>
            <ChampTexte id="ori-carnet-titre" libelle="Titre" valeur=titre requis=true/>
            <ZoneTexte id="ori-carnet-contenu" libelle="Texte" valeur=contenu/>
            <Selection id="ori-carnet-visibilite" libelle="Qui peut le lire" valeur=visibilite options=visibilites/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let t = titre.get_untracked().trim().to_string();
                    if t.is_empty() {
                        ecriture.erreur.set(Some("Donnez un titre.".to_string()));
                        return;
                    }
                    let (n, v) = (nature.get_untracked(), visibilite.get_untracked());
                    let c = contenu.get_untracked().trim().to_string();
                    ecriture.lancer(async move {
                        session::client().ori_carnet_ecrire(&n, &t, (!c.is_empty()).then_some(c.as_str()), &v).await?;
                        titre.set(String::new());
                        contenu.set(String::new());
                        Ok("Entrée ajoutée.".to_string())
                    });
                })>"Ajouter"</Bouton>
            </div>
        </details>
    }
}

/// L'élève, après consultation de sa fiche, demande une correction et lit la réponse.
#[component]
fn CorrectionFiche() -> impl IntoView {
    let demandes = LocalResource::new(|| async { session::client().psup_corrections(None).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| demandes.refetch()));
    let texte = RwSignal::new(String::new());
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match demandes.get() {
            Some(Ok(l)) => view! { <ul>{l.into_iter().map(|d| view! {
                <li>{d.texte} {d.reponse.map(|r| format!(" — réponse : {r}"))}</li>
            }).collect_view()}</ul> }.into_any(),
            _ => ().into_any(),
        }}
        <ZoneTexte id="ori-psup-correction" libelle="Demander une correction de ma fiche" valeur=texte/>
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let t = texte.get_untracked().trim().to_string();
                if t.is_empty() {
                    ecriture.erreur.set(Some("Expliquez la correction attendue.".to_string()));
                    return;
                }
                ecriture.lancer(async move {
                    session::client().psup_correction_demander(&t).await?;
                    texte.set(String::new());
                    Ok("Demande envoyée.".to_string())
                });
            })>"Envoyer la demande"</Bouton>
        </div>
    }
}
