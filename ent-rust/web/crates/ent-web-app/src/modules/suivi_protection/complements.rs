//! Compléments du socle 36 à l'écran : suites d'une IP (pièces, co-rédacteur, accusé, exemplaire), relances, modèles du
//! département et mesures connues, captures d'une préoccupation, repères sur la fiche de l'élève, notes héritées, accès
//! des parents d'un élève majeur, réquisitions et périmètre de fuite. Le serveur décide de tout ; un refus s'affiche.

use ent_web_api::SuitesIpDto;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::html::Input;
use leptos::prelude::*;
use uuid::Uuid;

use super::preoccupations::libelles;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use crate::modules::cahier::fichiers::{lire_fichier_choisi, Lecture};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

fn date_saisie(v: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(v.trim(), "%Y-%m-%d").ok()
}

/// Choix d'un PDF ou d'une image ; `on_fichier` reçoit le nom et le contenu en base64.
#[component]
pub(super) fn ChoixFichier(
    #[prop(into)] id: String,
    #[prop(into)] libelle: String,
    ecriture: Ecriture,
    on_fichier: Callback<(String, String)>,
) -> impl IntoView {
    let champ: NodeRef<Input> = NodeRef::new();
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        leptos::task::spawn_local(async move {
            use base64::Engine;
            match lire_fichier_choisi(&input).await {
                Lecture::Fichier(f) => on_fichier.run((
                    f.nom,
                    base64::engine::general_purpose::STANDARD.encode(&f.octets),
                )),
                Lecture::Aucun => {}
                Lecture::Refuse(m) => ecriture.erreur.set(Some(m)),
            }
        });
    };
    let pour = id.clone();
    view! {
        <label class="ui-champ" for=pour>
            <span>{libelle}</span>
            <input id=id class="ui-champ__controle" type="file" accept="application/pdf,image/png,image/jpeg" node_ref=champ on:change=choisir/>
        </label>
    }
}

/// Sur le dossier ouvert : exemplaire, co-rédacteur, pièces, accusés.
#[component]
pub(super) fn ComplementsDossier(
    id: Uuid,
    close: bool,
    suites: Option<SuitesIpDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let cellule = suites.is_some();
    view! {
        {(!close).then(|| view! {
            <RecherchePersonnel id="prot-co" libelle="Inviter un co-rédacteur" action="Inviter"
                on_choisir=Callback::new(move |(user, nom): (Uuid, String)| ecriture.lancer(async move {
                    session::client().protection_co_redacteur(id, user).await.map(|()| format!("{nom} peut rédiger avec vous."))
                }))/>
            <ChoixFichier id="prot-piece" libelle="Joindre une pièce (PDF ou image)" ecriture=ecriture
                on_fichier=Callback::new(move |(nom, b64): (String, String)| ecriture.lancer(async move {
                    session::client().protection_piece_deposer(id, &nom, &b64).await.map(|()| "Pièce jointe au dossier.".to_string())
                }))/>
        })}
        {cellule.then(|| view! {
            <p><a class="ui-btn ui-btn--secondaire" href=format!("/web/api/suivi/protection/dossiers/{id}/exemplaire.pdf") download="exemplaire.pdf">
                "Exemplaire PDF à votre nom"</a></p>
        })}
        {suites.map(|s| view! {
            {(!s.pieces.is_empty()).then(|| view! {
                <h3>"Pièces"</h3>
                <ul>{s.pieces.iter().enumerate().map(|(i, objet)| view! {
                    <li><a href=format!("/web/api/suivi/protection/dossiers/{id}/pieces/{objet}") download="">{format!("Pièce {}", i + 1)}</a></li>
                }).collect_view()}</ul>
            })}
            {s.transmissions.into_iter().filter(|t| t.accuse_objet_id.is_none()).map(|t| {
                let tid = t.id;
                view! {
                    <ChoixFichier id=format!("prot-accuse-{tid}")
                        libelle=format!("Accusé de réception de l'envoi du {}", date_heure_paris(t.transmis_le))
                        ecriture=ecriture
                        on_fichier=Callback::new(move |(nom, b64): (String, String)| ecriture.lancer(async move {
                            session::client().protection_accuse_deposer(tid, &nom, &b64).await.map(|()| "Accusé déposé.".to_string())
                        }))/>
                }
            }).collect_view()}
        })}
    }
}

/// Modèle du département : proposé pour commencer un texte vide.
#[component]
pub(super) fn ModeleDepart(nature: String, texte: RwSignal<String>) -> impl IntoView {
    let modele = LocalResource::new(move || {
        let n = nature.clone();
        async move { session::client().protection_modele(&n).await }
    });
    view! {
        {move || modele.get().and_then(|m| m.ok()).flatten().map(|m| {
            let t = m.texte.clone();
            view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    if texte.get_untracked().trim().is_empty() { texte.set(t.clone()); }
                })>{format!("Partir du modèle « {} »", m.libelle)}</Bouton>
            }
        })}
    }
}

/// Dossiers transmis restés sans retour (cellule seulement ; rien ne s'affiche sinon).
#[component]
pub(super) fn Relances(version: RwSignal<u32>, ouvert: RwSignal<Option<Uuid>>) -> impl IntoView {
    let relances = LocalResource::new(move || {
        version.get();
        async { session::client().protection_relances().await }
    });
    view! {
        {move || relances.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|l| view! {
            <Alerte niveau=Niveau::Avertissement titre=format!("{} dossier(s) transmis sans retour : à relancer", l.len())>
                {l.into_iter().enumerate().map(|(i, d)| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(Some(d)))>{format!("Ouvrir le dossier à relancer n° {}", i + 1)}</Bouton>
                }).collect_view()}
            </Alerte>
        })}
    }
}

/// Modèles d'IP du département (paramétrage).
#[component]
pub(super) fn ModelesIp(ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let nature = RwSignal::new("ip".to_string());
    let libelle = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    view! {
        <Show when=move || moteur.get().a("suivi.parametrer")>
            <section aria-labelledby="mod-ip-titre">
                <h2 id="mod-ip-titre">"Modèle du département"</h2>
                <p class="texte-attenue">"Une nouvelle version remplace le modèle proposé aux rédacteurs ; les textes déjà écrits ne changent pas."</p>
                <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let (n, l, t) = (nature.get_untracked(), libelle.get_untracked(), texte.get_untracked());
                    ecriture.lancer(async move {
                        session::client().protection_modele_charger(&n, &l, &t).await.map(|()| "Modèle enregistré.".to_string())
                    });
                }>
                    <Selection id="mod-ip-nature" libelle="Démarche" valeur=nature options=super::modele::options_nature()/>
                    <ChampTexte id="mod-ip-libelle" libelle="Intitulé" valeur=libelle requis=true/>
                    <ZoneTexte id="mod-ip-texte" libelle="Trame du modèle" valeur=texte requis=true/>
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Charger le modèle"</Bouton>
                </form>
            </section>
        </Show>
    }
}

/// Mesures de protection connues (cellule) : qui joindre à l'aide sociale à l'enfance.
#[component]
pub(super) fn MesuresConnues(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let mesures = LocalResource::new(move || {
        version.get();
        async {
            let l = session::client().protection_mesures().await?;
            let noms = libelles(l.iter().map(|m| m.eleve_id).collect()).await;
            Ok::<_, ent_web_api::ApiError>((l, noms))
        }
    });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let type_code = RwSignal::new("placement".to_string());
    let nom = RwSignal::new(String::new());
    let tel = RwSignal::new(String::new());
    let mel = RwSignal::new(String::new());
    let depuis = RwSignal::new(String::new());
    view! {
        {move || mesures.get().and_then(|r| r.ok()).map(|(l, noms)| view! {
            <section aria-labelledby="mesures-titre">
                <h2 id="mesures-titre">"Mesures de protection connues"</h2>
                <p class="texte-attenue">"Le secrétariat ne voit que la personne à joindre, sans motif ni nature de la mesure."</p>
                <ul class="jvs-liste">
                    {l.into_iter().map(|m| {
                        let id = m.id;
                        let e = noms.get(&m.eleve_id).cloned().unwrap_or_else(|| "Élève".to_string());
                        view! {
                            <li class="jvs-ligne">
                                <p>{format!("{e} : {} depuis le {}, joindre {} {} {}",
                                    if m.type_code == "placement" { "placement" } else { "mesure éducative" },
                                    date_longue(m.depuis), m.contact_nom,
                                    m.contact_telephone.unwrap_or_default(), m.contact_courriel.unwrap_or_default())}</p>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().protection_mesure_clore(id).await.map(|()| "Mesure close.".to_string())
                                }))>"La mesure a pris fin"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let (Some((id, _)), Some(d)) = (eleve.get_untracked(), date_saisie(&depuis.get_untracked())) else {
                        ecriture.erreur.set(Some("Choisissez l'élève et la date de début.".into()));
                        return;
                    };
                    let (t, n, p, m) = (type_code.get_untracked(), nom.get_untracked(), tel.get_untracked(), mel.get_untracked());
                    eleve.set(None);
                    ecriture.lancer(async move {
                        session::client().protection_mesure_saisir(id, &t, &n, &p, &m, d).await.map(|()| "Mesure enregistrée.".to_string())
                    });
                }>
                    {move || match eleve.get() {
                        Some((_, n)) => view! { <p>{format!("Élève : {n}")}</p> }.into_any(),
                        None => view! { <RechercheEleve id="mesure-eleve" libelle="Élève" on_choisir=Callback::new(move |x| eleve.set(Some(x)))/> }.into_any(),
                    }}
                    <Selection id="mesure-type" libelle="Type" valeur=type_code options=vec![("placement".to_string(), "Placement".to_string()), ("mesure_educative".to_string(), "Mesure éducative".to_string())]/>
                    <ChampTexte id="mesure-nom" libelle="Personne à joindre" valeur=nom requis=true/>
                    <ChampTexte id="mesure-tel" libelle="Téléphone" valeur=tel genre="tel"/>
                    <ChampTexte id="mesure-mel" libelle="Courriel" valeur=mel genre="email"/>
                    <ChampTexte id="mesure-depuis" libelle="Depuis le" valeur=depuis genre="date" requis=true/>
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                </form>
            </section>
        })}
    }
}

/// Agrégats de l'année pour le pilotage (effectifs de moins de cinq masqués).
#[component]
pub(super) fn StatistiquesSuivi() -> impl IntoView {
    let stats = LocalResource::new(|| async { session::client().suivi_statistiques().await });
    let n = |v: Option<i64>| {
        v.map(|v| v.to_string())
            .unwrap_or_else(|| "moins de 5".to_string())
    };
    view! {
        {move || stats.get().and_then(|r| r.ok()).map(|s| view! {
            <section aria-labelledby="suivi-stats-titre">
                <h2 id="suivi-stats-titre">{format!("Activité {}", s.annee)}</h2>
                <ul>
                    <li>{format!("Entretiens : {}", n(s.entretiens))}</li>
                    <li>{format!("Demandes d'élèves : {}", n(s.demandes_eleves))}</li>
                    <li>{format!("Situations suivies en veille : {}", n(s.situations_veille))}</li>
                    <li>{format!("Aides demandées au fonds social : {}", n(s.aides_demandees))}</li>
                </ul>
            </section>
        })}
    }
}

/// Lien « Signaler une préoccupation » depuis un autre écran : l'élève, l'origine et la référence suivent (SOC-121).
/// Aucun texte ne passe par l'adresse ni ne reste dans le module d'origine.
#[component]
pub fn LienPreoccupation(
    origine: &'static str,
    #[prop(optional)] eleve_id: Option<Uuid>,
    #[prop(optional)] reference: Option<Uuid>,
    /// Version courte, pour une ligne de tableau.
    #[prop(optional)]
    discret: bool,
    #[prop(optional, into)] nom: String,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let mut href = format!("/web/suivi/preoccupations?origine={origine}");
    if let Some(e) = eleve_id {
        href.push_str(&format!("&eleve={e}"));
    }
    if let Some(r) = reference {
        href.push_str(&format!("&ref={r}"));
    }
    let classe = if discret {
        "appel-eleve__preoccupation"
    } else {
        "ui-btn ui-btn--secondaire"
    };
    let libelle = if discret {
        "Signaler"
    } else {
        "Signaler une préoccupation"
    };
    view! {
        <Show when=move || moteur.get().a("suivi.preoccupation.signaler")>
            <a class=classe href=href.clone()>{libelle}{(!nom.is_empty()).then(|| view! { <span class="ui-sr">{format!(" une préoccupation sur {nom}")}</span> })}</a>
        </Show>
    }
}

/// Repères de suivi sur la fiche de l'élève : pastille « suivi en cours », personne à joindre, signalement.
#[component]
pub fn SuiviSurFiche(eleve_id: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let pastille = LocalResource::new(move || {
        let ok = moteur.get().a("suivi.pastille.lire");
        async move {
            if ok {
                session::client().suivi_pastille(eleve_id).await.ok()
            } else {
                None
            }
        }
    });
    let contacts = LocalResource::new(move || {
        let ok = moteur.get().a("dossier.lire");
        async move {
            if ok {
                session::client()
                    .suivi_contacts_ase(eleve_id)
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            }
        }
    });
    view! {
        {move || pastille.get().flatten().and_then(|p| match p {
            ent_web_api::PastilleDto::Oui(f) => Some(view! {
                <p><Badge libelle=if f == "cellule_de_veille" { "Suivi par la cellule de veille" } else { "Accompagnement en cours" } ton=TonEtat::Neutre/></p>
            }),
            ent_web_api::PastilleDto::Inconnu => None,
        })}
        {move || contacts.get().filter(|l| !l.is_empty()).map(|l| view! {
            <Alerte niveau=Niveau::Info titre="Aide sociale à l'enfance : personne à joindre pour cet élève">
                <ul>{l.into_iter().map(|c| view! {
                    <li>{format!("{} {} {}", c.contact_nom, c.contact_telephone.unwrap_or_default(), c.contact_courriel.unwrap_or_default())}</li>
                }).collect_view()}</ul>
            </Alerte>
        })}
        <p><LienPreoccupation eleve_id=eleve_id origine="direct"/></p>
    }
}

/// Notes héritées de l'ancien dossier (psychologue seulement) : les conserver jusqu'au cabinet ou les détruire.
#[component]
pub(super) fn NotesHeritees(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let notes = LocalResource::new(move || {
        version.get();
        async {
            let l = session::client().suivi_heritage().await?;
            let noms = libelles(l.iter().map(|m| m.eleve_id).collect()).await;
            Ok::<_, ent_web_api::ApiError>((l, noms))
        }
    });
    let confirmer = RwSignal::new(None::<Uuid>);
    view! {
        {move || notes.get().and_then(|r| r.ok()).filter(|(l, _)| !l.is_empty()).map(|(l, noms)| view! {
            <section aria-labelledby="herit-titre">
                <h2 id="herit-titre">"Notes de l'ancien dossier"</h2>
                <p class="texte-attenue">"Lisibles par vous seul. Vous les gardez en attendant le cabinet, ou vous les détruisez : un procès-verbal sans contenu reste."</p>
                <ul class="jvs-liste">
                    {l.into_iter().map(|n| {
                        let id = n.source_id;
                        let source = n.source.clone();
                        let e = noms.get(&n.eleve_id).cloned().unwrap_or_else(|| "Élève".to_string());
                        let quoi = match n.jour { Some(j) => format!("{e} : entretien du {}", date_longue(j)), None => format!("{e} : dossier") };
                        let (s1, s2) = (source.clone(), source);
                        view! {
                            <li class="jvs-ligne">
                                <h3>{quoi}</h3>
                                <pre class="texte-protege">{n.note}</pre>
                                {n.conservee_le.map(|d| view! { <p class="texte-attenue">{format!("Conservation décidée le {}", date_heure_paris(d))}</p> })}
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    let s = s1.clone();
                                    ecriture.lancer(async move { session::client().suivi_heritage_decider(&s, id, false).await.map(|()| "Note conservée.".to_string()) });
                                })>"Conserver"</Bouton>
                                {move || (confirmer.get() == Some(id)).then(|| {
                                    let s = s2.clone();
                                    view! {
                                        <Bouton variante=Variante::Danger on_click=Callback::new(move |_| {
                                            let s = s.clone();
                                            ecriture.lancer(async move { session::client().suivi_heritage_decider(&s, id, true).await.map(|()| "Note détruite.".to_string()) });
                                        })>"Confirmer la destruction définitive"</Bouton>
                                    }
                                })}
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(Some(id)))>"Détruire"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

/// L'élève majeur ouvre ou retire l'accès d'un responsable aux messages le concernant (SOC-251).
#[component]
pub(super) fn AccesParents() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let responsables = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_responsables_majeur().await }
    });
    // Mineur, ou niveau 1 inactif : le serveur refuse, la section ne s'affiche pas.
    view! {
        {move || responsables.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|l| view! {
            <section aria-labelledby="acces-parents-titre">
                <h2 id="acces-parents-titre">"Ce que mes parents peuvent recevoir"</h2>
                <p class="texte-attenue">"Vous êtes majeur : rien n'est communiqué à vos parents sans votre accord. Vous pouvez le retirer à tout moment."</p>
                <RetourEcriture ecriture=ecriture/>
                <ul class="jvs-liste">
                    {l.into_iter().map(|r| {
                        let (user, acces) = (r.user_id, r.acces_id);
                        view! {
                            <li class="jvs-ligne">
                                <h3>{r.nom}</h3>
                                {match acces {
                                    Some(a) => view! {
                                        <Badge libelle="Accès ouvert" ton=TonEtat::Ok/>
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().suivi_acces_majeur_revoquer(a).await.map(|()| "Accès retiré.".to_string())
                                        }))>"Retirer l'accès"</Bouton>
                                    }.into_any(),
                                    None => view! {
                                        <Badge libelle="Aucun accès" ton=TonEtat::Neutre/>
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().suivi_acces_majeur_accorder(user).await.map(|()| "Accès ouvert.".to_string())
                                        }))>"Ouvrir l'accès"</Bouton>
                                    }.into_any(),
                                }}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

/// Réquisitions judiciaires reçues et périmètre d'un compte compromis.
#[component]
pub(super) fn RequisitionsEtFuite(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let requisitions = LocalResource::new(move || {
        version.get();
        async {
            let l = session::client().suivi_requisitions().await?;
            let noms = libelles(l.iter().map(|m| m.eleve_id).collect()).await;
            Ok::<_, ent_web_api::ApiError>((l, noms))
        }
    });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let reference = RwSignal::new(String::new());
    let autorite = RwSignal::new(String::new());
    let recue = RwSignal::new(String::new());
    let compte = RwSignal::new(None::<(Uuid, String)>);
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let perimetre = RwSignal::new(None::<String>);
    view! {
        {move || requisitions.get().and_then(|r| r.ok()).map(|(l, noms)| view! {
            <section aria-labelledby="req-titre">
                <h2 id="req-titre">"Réquisitions judiciaires"</h2>
                {l.is_empty().then(|| view! { <EtatVide titre="Aucune réquisition" message="Rien n'est inscrit au registre."/> })}
                <ul class="jvs-liste">
                    {l.into_iter().map(|r| {
                        let id = r.id;
                        let e = noms.get(&r.eleve_id).cloned().unwrap_or_else(|| "Élève".to_string());
                        view! {
                            <li class="jvs-ligne">
                                <p>{format!("{} ({}) du {} : {e}", r.reference, r.autorite, date_longue(r.recue_le))}</p>
                                {match r.repondue_le {
                                    Some(d) => view! { <Badge libelle=format!("Répondue le {}", date_longue(d)) ton=TonEtat::Ok/> }.into_any(),
                                    None => view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().suivi_requisition_repondre(id, "main_propre").await.map(|()| "Réponse consignée (remise en main propre).".to_string())
                                        }))>"Remise en main propre (passkey)"</Bouton>
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().suivi_requisition_repondre(id, "courrier").await.map(|()| "Réponse consignée (courrier).".to_string())
                                        }))>"Envoyée par courrier (passkey)"</Bouton>
                                    }.into_any(),
                                }}
                            </li>
                        }
                    }).collect_view()}
                </ul>
                <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let (Some((id, _)), Some(d)) = (eleve.get_untracked(), date_saisie(&recue.get_untracked())) else {
                        ecriture.erreur.set(Some("Choisissez l'élève et la date de réception.".into()));
                        return;
                    };
                    let (r, a) = (reference.get_untracked(), autorite.get_untracked());
                    eleve.set(None);
                    ecriture.lancer(async move {
                        session::client().suivi_requisition_inscrire(id, &r, &a, d).await.map(|()| "Réquisition inscrite.".to_string())
                    });
                }>
                    {move || match eleve.get() {
                        Some((_, n)) => view! { <p>{format!("Élève : {n}")}</p> }.into_any(),
                        None => view! { <RechercheEleve id="req-eleve" libelle="Élève concerné" on_choisir=Callback::new(move |x| eleve.set(Some(x)))/> }.into_any(),
                    }}
                    <ChampTexte id="req-ref" libelle="Référence" valeur=reference requis=true/>
                    <ChampTexte id="req-aut" libelle="Autorité requérante" valeur=autorite requis=true/>
                    <ChampTexte id="req-date" libelle="Reçue le" valeur=recue genre="date" requis=true/>
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Inscrire"</Bouton>
                </form>
            </section>
        })}
        <Show when=move || moteur.get().a("suivi.journal.lire")>
            <section aria-labelledby="fuite-titre">
                <h2 id="fuite-titre">"Périmètre d'un compte compromis"</h2>
                {move || match compte.get() {
                    Some((_, n)) => view! { <p>{format!("Compte : {n}")}</p> }.into_any(),
                    None => view! { <RecherchePersonnel id="fuite-compte" libelle="Compte concerné" on_choisir=Callback::new(move |x| compte.set(Some(x)))/> }.into_any(),
                }}
                <ChampTexte id="fuite-du" libelle="Du" valeur=du genre="date"/>
                <ChampTexte id="fuite-au" libelle="Au" valeur=au genre="date"/>
                <Bouton on_click=Callback::new(move |_| {
                    let (Some((c, _)), Some(d), Some(a)) = (compte.get_untracked(), date_saisie(&du.get_untracked()), date_saisie(&au.get_untracked())) else {
                        ecriture.erreur.set(Some("Choisissez le compte et la période.".into()));
                        return;
                    };
                    leptos::task::spawn_local(async move {
                        match session::client().suivi_fuite(c, d, a).await {
                            Ok(p) => {
                                let noms = libelles(p.eleves.clone()).await;
                                let mut t = format!("Élèves concernés : {}\n", p.eleves.len());
                                for e in &p.eleves {
                                    t.push_str(&format!("- {}\n", noms.get(e).cloned().unwrap_or_else(|| "Élève".to_string())));
                                }
                                for l in p.lignes {
                                    t.push_str(&format!("{} / {} : {} accès, {} objet(s)\n", l.cercle, l.categorie, l.acces, l.objets));
                                }
                                perimetre.set(Some(t));
                            }
                            Err(e) => ecriture.erreur.set(Some(crate::noyau::ecriture::message_echec(e))),
                        }
                    });
                })>"Évaluer"</Bouton>
                {move || perimetre.get().map(|t| view! { <pre class="texte-protege">{t}</pre> })}
            </section>
        </Show>
    }
}

/// Captures qu'un émetteur joint à la préoccupation qu'il vient de transmettre (SOC-302).
#[component]
pub(super) fn JoindreCapture(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    view! {
        <ChoixFichier id="pre-capture" libelle="Joindre une capture à la préoccupation envoyée (PDF ou image, cinq au plus)" ecriture=ecriture
            on_fichier=Callback::new(move |(nom, b64): (String, String)| ecriture.lancer(async move {
                session::client().preoccupation_capture_joindre(id, &nom, &b64).await.map(|()| "Capture jointe.".to_string())
            }))/>
    }
}

/// Captures jointes, pour le destinataire.
#[component]
pub(super) fn CapturesJointes(id: Uuid) -> impl IntoView {
    let captures =
        LocalResource::new(
            move || async move { session::client().preoccupation_captures(id).await },
        );
    view! {
        {move || match captures.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des captures…"/> }.into_any(),
            Some(r) => r.ok().filter(|l| !l.is_empty()).map(|l| view! {
                <ul>{l.into_iter().enumerate().map(|(i, o)| view! {
                    <li><a href=format!("/web/api/suivi/preoccupations/{id}/captures/{o}") download="">{format!("Capture {}", i + 1)}</a></li>
                }).collect_view()}</ul>
            }).into_any(),
        }}
    }
}
