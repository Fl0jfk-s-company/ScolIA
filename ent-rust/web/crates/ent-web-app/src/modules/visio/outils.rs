//! Dans la salle : main levée, réactions, sondage, sous-groupes, conversation écrite et modération. Les droits, les
//! verrous et les règles (qui peut écrire à qui, mineurs, chat fermé) sont ceux du serveur : un refus est affiché tel
//! quel.

use ent_web_api::{ApiError, GesteModeration, ParticipantSalleVisio, SondageSalleVisio};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Niveau, Selection, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele::{
    libelle_motif_signalement, ligne_message, moderateur, repartir, reponses_de_sondage,
    sondage_lancable, MOTIFS_EXCLUSION, MOTIFS_SIGNALEMENT, REACTIONS,
};
use super::salle::Salle;
use crate::noyau::session::{self, use_session};

/// Un geste de salle à la fois : appel, puis relecture ; un refus est dit.
fn geste<F>(salle: Salle, occupe: RwSignal<bool>, f: F)
where
    F: std::future::Future<Output = Result<(), ApiError>> + 'static,
{
    if occupe.get_untracked() {
        return;
    }
    occupe.set(true);
    spawn_local(async move {
        let r = f.await;
        let _ = occupe.try_set(false);
        match r {
            Ok(()) => salle.actualiser(),
            Err(e) => salle.signaler_echec(e),
        }
    });
}

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

/// L'identifiant de la personne connectée, lu une fois par composant.
fn moi_memo() -> Memo<Option<Uuid>> {
    let contexte = use_session();
    Memo::new(move |_| contexte.moi.get().and_then(Result::ok).map(|m| m.user_id))
}

fn moi_dans(salle: Salle, moi: Option<Uuid>) -> Option<ParticipantSalleVisio> {
    salle
        .serveur
        .with(|s| s.iter().find(|p| Some(p.personne_id) == moi).cloned())
}

/// Ce que chaque personne de la salle peut faire : main, réaction, signalement, sondage, sous-groupe.
#[component]
pub(super) fn OutilsDeSalle(salle: Salle) -> impl IntoView {
    let occupe = RwSignal::new(false);
    let motif = RwSignal::new("intrus".to_string());
    let signale = RwSignal::new(false);
    let moi = moi_memo();
    let main = Memo::new(move |_| moi_dans(salle, moi.get()).is_some_and(|p| p.main_levee));
    let groupe = Memo::new(move |_| salle.classe.with(|c| c.sous_groupe_id));
    let lever = move |_| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        let levee = !main.get_untracked();
        geste(salle, occupe, async move {
            session::client().visio_lever_main(s, levee).await
        });
    };
    let reagir = move |code: &'static str| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        geste(salle, occupe, async move {
            session::client()
                .visio_ecrire(s, "reaction", code, None)
                .await
        });
    };
    let signaler = move |_| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        let m = motif.get_untracked();
        geste(salle, occupe, async move {
            session::client().visio_signaler(s, &m).await?;
            signale.set(true);
            Ok(())
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="visio-outils">
            <h2 id="visio-outils" class="vs-section-titre">"Participer"</h2>
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(lever)>
                    {move || if main.get() { "Baisser la main" } else { "Lever la main" }}
                </Bouton>
                {REACTIONS.iter().map(|(code, libelle)| {
                    let code = *code;
                    view! {
                        <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| reagir(code))>
                            {*libelle}
                        </Bouton>
                    }
                }).collect_view()}
            </div>
            {move || groupe.get().map(|g| {
                let dedans = salle.dans_groupe.get() == Some(g);
                view! {
                    <Alerte niveau=Niveau::Info titre="Un sous-groupe vous attend">
                        {(!dedans).then(|| view! {
                            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| salle.rejoindre_groupe(g))>
                                "Rejoindre mon sous-groupe"
                            </Bouton>
                        })}
                        {dedans.then(|| view! { <p>"Vous êtes avec votre sous-groupe. Vous reviendrez dans la salle quand l'hôte vous rappellera."</p> })}
                    </Alerte>
                }
            })}
            <Sondage salle=salle occupe=occupe/>
            <details>
                <summary>"Signaler un problème"</summary>
                <Selection id="visio-signal" libelle="Ce qui se passe" valeur=motif options=options(&MOTIFS_SIGNALEMENT)/>
                <Bouton variante=Variante::Danger en_cours=occupe on_click=Callback::new(signaler)>"Prévenir l'hôte"</Bouton>
                {move || signale.get().then(|| view! { <Alerte niveau=Niveau::Succes titre="Signalement envoyé à l'hôte."/> })}
            </details>
        </section>
    }
}

/// Le dernier sondage : y répondre, puis lire les résultats une fois clos (l'hôte les voit en direct).
#[component]
fn Sondage(salle: Salle, occupe: RwSignal<bool>) -> impl IntoView {
    let repondre = move |sondage: Uuid, rang: Option<i16>| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        geste(salle, occupe, async move {
            session::client()
                .visio_repondre_sondage(s, sondage, rang)
                .await
        });
    };
    view! {
        {move || salle.sondage.get().map(|sondage: SondageSalleVisio| {
            let id = sondage.id;
            let hote = salle.classe.with_untracked(|c| moderateur(&c.role));
            let ma_reponse = sondage.ma_reponse;
            let clos = sondage.clos;
            let annonce = if sondage.nominatif { "Sondage nominatif : l'hôte voit qui répond quoi." } else { "Sondage anonyme." };
            view! {
                <div>
                    <h3>{sondage.question}</h3>
                    <p class="texte-attenue">{if clos { "Sondage clos." } else { annonce }}</p>
                    <ul class="jvs-liste">
                        {sondage.options.into_iter().map(|(rang, libelle, nombre)| {
                            let choisi = ma_reponse == Some(rang);
                            view! {
                                <li class="jvs-ligne">
                                    <span>
                                        {libelle.clone()}
                                        {nombre.map(|n| format!(" : {n}"))}
                                        {choisi.then_some(" (votre réponse)")}
                                    </span>
                                    {(!clos).then(|| view! {
                                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=occupe
                                            libelle_accessible=format!("Répondre {libelle}")
                                            on_click=Callback::new(move |_| repondre(id, Some(rang)))>
                                            "Répondre"
                                        </Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    {(hote && !clos).then(|| view! {
                        <Bouton variante=Variante::Discret en_cours=occupe on_click=Callback::new(move |_| repondre(id, None))>
                            "Clore le sondage"
                        </Bouton>
                    })}
                </div>
            }
        })}
    }
}

/// La conversation écrite de la salle. Elle disparaît à la fermeture, sauf réunion dont l'hôte la conserve.
#[component]
pub(super) fn Conversation(salle: Salle) -> impl IntoView {
    let occupe = RwSignal::new(false);
    let texte = RwSignal::new(String::new());
    let a_l_hote = RwSignal::new(false);
    // L'hôte à qui écrire en privé, pour qui n'est pas lui-même hôte.
    let hote = Memo::new(move |_| {
        salle.classe.with(|c| {
            (c.role != "hote")
                .then(|| c.participants.iter().find(|p| p.role == "hote" && p.admis))
                .flatten()
                .map(|p| p.personne_id)
        })
    });
    let envoyer = move |_| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() {
            return;
        }
        let prive = a_l_hote
            .get_untracked()
            .then(|| hote.get_untracked())
            .flatten();
        geste(salle, occupe, async move {
            session::client()
                .visio_ecrire(s, "message", &t, prive)
                .await?;
            let _ = texte.try_set(String::new());
            Ok(())
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="visio-conversation">
            <h2 id="visio-conversation" class="vs-section-titre">"Conversation écrite"</h2>
            <ul class="jvs-liste" aria-live="polite">
                {move || salle.classe.with(|c| {
                    c.messages.iter().map(|m| {
                        let ligne = ligne_message(m, &c.participants);
                        view! { <li class="jvs-ligne">{ligne}</li> }
                    }).collect_view()
                })}
            </ul>
            {move || if salle.classe.with(|c| c.chat_ouvert) {
                view! {
                    <ChampTexte id="visio-message" libelle="Votre message" valeur=texte/>
                    {move || hote.get().map(|_| view! {
                        <Case id="visio-message-hote" libelle="Envoyer à l'hôte seulement" coche=a_l_hote/>
                    })}
                    <Bouton variante=Variante::Secondaire en_cours=occupe
                        desactive=Signal::derive(move || texte.with(|t| t.trim().is_empty()))
                        on_click=Callback::new(envoyer)>
                        "Envoyer"
                    </Bouton>
                }.into_any()
            } else {
                view! { <p class="texte-attenue">"La conversation écrite est fermée."</p> }.into_any()
            }}
        </section>
    }
}

/// Une ligne de participant avec les gestes de l'hôte.
#[component]
fn LigneModeree(
    salle: Salle,
    personne: ParticipantSalleVisio,
    occupe: RwSignal<bool>,
) -> impl IntoView {
    let id = personne.personne_id;
    let nom = StoredValue::new(personne.nom.clone());
    let motif = RwSignal::new("comportement".to_string());
    let agir = move |g: GesteModeration| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        geste(salle, occupe, async move {
            session::client().visio_moderer(s, &g).await
        });
    };
    let mut etats = Vec::new();
    if personne.main_levee {
        etats.push("main levée");
    }
    if personne.parole_retiree {
        etats.push("parole retirée");
    }
    if personne.partage_autorise {
        etats.push("peut montrer son écran");
    }
    if personne.interprete {
        etats.push("interprète");
    }
    let suffixe = if etats.is_empty() {
        String::new()
    } else {
        format!(" ({})", etats.join(", "))
    };
    let (parole_retiree, partage, cohote) = (
        personne.parole_retiree,
        personne.partage_autorise,
        moderateur(&personne.role),
    );
    let bouton = move |libelle: &'static str, g: GesteModeration| {
        let g = StoredValue::new(g);
        view! {
            <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=occupe
                libelle_accessible=format!("{libelle} : {}", nom.get_value())
                on_click=Callback::new(move |_| agir(g.get_value()))>
                {libelle}
            </Bouton>
        }
    };
    view! {
        <li class="jvs-ligne">
            <span><strong>{personne.nom.clone()}</strong>{suffixe}</span>
            <span class="ra-actions">
                {personne.main_levee.then(|| bouton("Baisser la main", GesteModeration::BaisserMain { personne_id: id }))}
                {bouton("Couper le micro", GesteModeration::CouperMicro { personne_id: Some(id) })}
                {bouton("Éteindre la caméra", GesteModeration::EteindreCamera { personne_id: id })}
                {bouton(
                    if parole_retiree { "Rendre la parole" } else { "Retirer la parole" },
                    GesteModeration::Parole { personne_id: id, donnee: parole_retiree },
                )}
                {bouton(
                    if partage { "Ne plus laisser montrer" } else { "Laisser montrer son écran" },
                    GesteModeration::Partage { personne_id: id, autorise: !partage },
                )}
                {(!cohote && !personne.invite).then(|| bouton("Nommer co-hôte", GesteModeration::Cohote { personne_id: id }))}
                {(!cohote && salle.deliberation()).then(|| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=occupe
                        libelle_accessible=format!("Mettre à part : {}", nom.get_value())
                        on_click=Callback::new(move |_| {
                            let Some(s) = salle.session.get_untracked() else { return };
                            geste(salle, occupe, async move { session::client().visio_mettre_a_part(s, &[id]).await });
                        })>
                        "Mettre à part (délibération)"
                    </Bouton>
                })}
            </span>
            <details>
                <summary>"Faire sortir"</summary>
                <Selection id=format!("visio-motif-{id}") libelle="Motif" valeur=motif options=options(&MOTIFS_EXCLUSION)/>
                <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=occupe
                    on_click=Callback::new(move |_| agir(GesteModeration::Exclure {
                        personne_id: id,
                        motif_code: motif.get_untracked(),
                    }))>
                    "Faire sortir de la salle"
                </Bouton>
            </details>
        </li>
    }
}

/// La modération : réglages de la salle, participants, signalements, sondage et sous-groupes.
#[component]
pub(super) fn Moderation(salle: Salle) -> impl IntoView {
    let hote = Memo::new(move |_| salle.classe.with(|c| moderateur(&c.role)));
    view! {
        {move || hote.get().then(|| view! { <PanneauModeration salle=salle/> })}
    }
}

#[component]
fn PanneauModeration(salle: Salle) -> impl IntoView {
    let occupe = RwSignal::new(false);
    let agir = move |g: GesteModeration| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        geste(salle, occupe, async move {
            session::client().visio_moderer(s, &g).await
        });
    };
    let verrouillee = Memo::new(move |_| salle.classe.with(|c| c.verrouillee));
    let micros = Memo::new(move |_| salle.classe.with(|c| c.micros_verrouilles));
    let cameras = Memo::new(move |_| salle.classe.with(|c| c.cameras_verrouillees));
    let chat = Memo::new(move |_| salle.classe.with(|c| c.chat_ouvert));
    let annonce = RwSignal::new(String::new());
    let annoncer = move |_| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        let t = annonce.get_untracked().trim().to_string();
        geste(salle, occupe, async move {
            session::client()
                .visio_ecrire(s, "annonce", &t, None)
                .await?;
            let _ = annonce.try_set(String::new());
            Ok(())
        });
    };
    let conserver = move |_| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        geste(salle, occupe, async move {
            session::client().visio_conserver_chat(s).await
        });
    };
    let conservable = salle.contexte_reunion();
    let moi = moi_memo();
    view! {
        <section class="ra-section" aria-labelledby="visio-moderation">
            <h2 id="visio-moderation" class="vs-section-titre">"Modération"</h2>
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| agir(GesteModeration::AdmettreTous))>
                    "Admettre tous les membres de l'établissement"
                </Bouton>
                <Bouton variante=Variante::Secondaire en_cours=occupe
                    on_click=Callback::new(move |_| agir(GesteModeration::VerrouillerSalle { verrouille: !verrouillee.get_untracked() }))>
                    {move || if verrouillee.get() { "Rouvrir la salle aux arrivées" } else { "Fermer la salle aux arrivées" }}
                </Bouton>
                <Bouton variante=Variante::Secondaire en_cours=occupe
                    on_click=Callback::new(move |_| agir(GesteModeration::CouperMicro { personne_id: None }))>
                    "Couper tous les micros"
                </Bouton>
                <Bouton variante=Variante::Secondaire en_cours=occupe
                    on_click=Callback::new(move |_| agir(GesteModeration::VerrouillerMicros { verrouille: !micros.get_untracked() }))>
                    {move || if micros.get() { "Laisser les micros" } else { "Bloquer les micros des élèves" }}
                </Bouton>
                <Bouton variante=Variante::Secondaire en_cours=occupe
                    on_click=Callback::new(move |_| agir(GesteModeration::VerrouillerCameras { verrouille: !cameras.get_untracked() }))>
                    {move || if cameras.get() { "Laisser les caméras" } else { "Bloquer les caméras des élèves" }}
                </Bouton>
                <Bouton variante=Variante::Secondaire en_cours=occupe
                    on_click=Callback::new(move |_| agir(GesteModeration::Chat { ouvert: !chat.get_untracked() }))>
                    {move || if chat.get() { "Fermer la conversation écrite" } else { "Ouvrir la conversation écrite" }}
                </Bouton>
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| agir(GesteModeration::Prolonger))>
                    "Prolonger de 15 minutes"
                </Bouton>
                {conservable.then(|| view! {
                    <Bouton variante=Variante::Discret en_cours=occupe on_click=Callback::new(conserver)>
                        "Conserver la conversation pour le compte rendu"
                    </Bouton>
                })}
            </div>
            {move || {
                let signalements = salle.classe.with(|c| c.signalements.clone());
                (!signalements.is_empty()).then(|| view! {
                    <Alerte niveau=Niveau::Avertissement titre="Signalements à traiter">
                        <ul class="jvs-liste">
                            {signalements.into_iter().map(|(id, motif)| view! {
                                <li class="jvs-ligne">
                                    <span>{libelle_motif_signalement(&motif)}</span>
                                    <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=occupe
                                        on_click=Callback::new(move |_| agir(GesteModeration::TraiterSignalement { signalement_id: id }))>
                                        "Traité"
                                    </Bouton>
                                </li>
                            }).collect_view()}
                        </ul>
                    </Alerte>
                })
            }}
            <ul class="jvs-liste">
                {move || {
                    let moi = moi.get();
                    salle.serveur.with(|s| {
                        s.iter()
                            .filter(|p| p.admis && Some(p.personne_id) != moi)
                            .cloned()
                            .collect::<Vec<_>>()
                    })
                    .into_iter()
                    .map(|p| view! { <LigneModeree salle=salle personne=p occupe=occupe/> })
                    .collect_view()
                }}
            </ul>
            <details>
                <summary>"Annonce à toute la salle"</summary>
                <ChampTexte id="visio-annonce" libelle="Texte de l'annonce" valeur=annonce/>
                <Bouton variante=Variante::Secondaire en_cours=occupe
                    desactive=Signal::derive(move || annonce.with(|a| a.trim().is_empty()))
                    on_click=Callback::new(annoncer)>
                    "Annoncer"
                </Bouton>
            </details>
            <NouveauSondage salle=salle occupe=occupe/>
            <SousGroupes salle=salle occupe=occupe/>
        </section>
    }
}

#[component]
fn NouveauSondage(salle: Salle, occupe: RwSignal<bool>) -> impl IntoView {
    let question = RwSignal::new(String::new());
    let reponses = RwSignal::new("Oui\nNon".to_string());
    let nominatif = RwSignal::new(false);
    let lancer = move |_| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        let (q, r, n) = (
            question.get_untracked().trim().to_string(),
            reponses_de_sondage(&reponses.get_untracked()),
            nominatif.get_untracked(),
        );
        geste(salle, occupe, async move {
            session::client().visio_lancer_sondage(s, &q, &r, n).await?;
            let _ = question.try_set(String::new());
            Ok(())
        });
    };
    view! {
        <details>
            <summary>"Lancer un sondage"</summary>
            <ChampTexte id="visio-sondage-q" libelle="Question" valeur=question/>
            <ZoneTexte id="visio-sondage-r" libelle="Réponses (une par ligne, de 2 à 6)" valeur=reponses/>
            <Case id="visio-sondage-nom" libelle="Je veux voir qui répond quoi (annoncé à tous)" coche=nominatif/>
            <Bouton variante=Variante::Secondaire en_cours=occupe
                desactive=Signal::derive(move || !sondage_lancable(&question.get(), &reponses.get()))
                on_click=Callback::new(lancer)>
                "Lancer"
            </Bouton>
        </details>
    }
}

#[component]
fn SousGroupes(salle: Salle, occupe: RwSignal<bool>) -> impl IntoView {
    let nombre = RwSignal::new("2".to_string());
    let duree = RwSignal::new("10".to_string());
    // Les groupes formés pendant cette visite de la page : l'hôte peut entrer dans chacun.
    let formes = RwSignal::new(Vec::<(Uuid, i16)>::new());
    let former = move |_| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        let n = nombre.get_untracked().parse::<usize>().unwrap_or(0);
        let minutes = duree.get_untracked().parse::<i64>().unwrap_or(10);
        let groupes = salle.serveur.with_untracked(|p| repartir(p, n));
        if groupes.is_empty() {
            salle.signaler_echec(ApiError::Invalide(
                "Personne à répartir dans les sous-groupes pour le moment.".into(),
            ));
            return;
        }
        geste(salle, occupe, async move {
            let l = session::client()
                .visio_former_sous_groupes(s, &groupes, minutes)
                .await?;
            let _ = formes.try_set(l.iter().map(|g| (g.id, g.rang)).collect());
            Ok(())
        });
    };
    let rappeler = move |_| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        geste(salle, occupe, async move {
            session::client().visio_rappeler_sous_groupes(s).await?;
            let _ = formes.try_set(Vec::new());
            Ok(())
        });
    };
    let nombres: Vec<(String, String)> = (2..=8).map(|n| (n.to_string(), n.to_string())).collect();
    view! {
        <details>
            <summary>"Sous-groupes"</summary>
            <Selection id="visio-sg-n" libelle="Nombre de groupes (répartition automatique)" valeur=nombre options=nombres/>
            <ChampTexte id="visio-sg-d" libelle="Durée en minutes (1 à 120)" valeur=duree genre="number"/>
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(former)>"Former les groupes"</Bouton>
                <Bouton variante=Variante::Discret en_cours=occupe on_click=Callback::new(rappeler)>"Rappeler tout le monde"</Bouton>
                {move || formes.get().into_iter().map(|(g, rang)| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| salle.rejoindre_groupe(g))>
                        {format!("Entrer dans le groupe {rang}")}
                    </Bouton>
                }).collect_view()}
            </div>
        </details>
    }
}
