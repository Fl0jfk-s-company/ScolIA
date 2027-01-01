//! Fils de classe et de délégués (`/web/fils-classe`) : liste, ouverture par un adulte, lecture, réponse, modération.
//! Élèves et personnel seulement ; le serveur décide de tout. Le fil ouvert se relit toutes les quinze secondes.

use ent_web_api::{ClasseOuvrableFil, DetailFilClasse, FilClasse, MessageFilClasse};
use ent_web_ui::{
    Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_navigate, use_params_map};
use uuid::Uuid;

use crate::modules::collegues::relire_toutes_les;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

const BASE: &str = "/web/fils-classe";

/// Motifs proposés au signalement (les codes du serveur).
const MOTIFS: [(&str, &str); 5] = [
    ("moquerie", "Moquerie"),
    ("insulte", "Insulte"),
    ("menace", "Menace"),
    ("contenu_choquant", "Contenu choquant"),
    ("autre", "Autre"),
];

/// Identifiant d'envoi (`Uuid::new_v4` n'existe pas dans le navigateur, FRONTEND_LEPTOS §17).
fn nouvel_id() -> Uuid {
    #[cfg(target_arch = "wasm32")]
    {
        let alea = || (web_sys::js_sys::Math::random() * (u64::MAX as f64)) as u64;
        Uuid::from_u64_pair(alea(), alea())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Jamais exécuté côté serveur (l'envoi part d'un geste dans le navigateur).
        Uuid::nil()
    }
}

fn options_motifs() -> Vec<(String, String)> {
    MOTIFS
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

fn libelle_motif(code: &str) -> &'static str {
    MOTIFS
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Autre", |(_, l)| *l)
}

/// « Retiré » pour tous ; ses mots restent lisibles des adultes s'il a été signalé (le serveur ne les rend qu'à eux).
fn texte_message(m: &MessageFilClasse) -> String {
    match (m.retire, m.corps.is_empty()) {
        (false, _) => m.corps.clone(),
        (true, true) => "Message retiré.".to_string(),
        (true, false) => format!("Message retiré ; il disait : {}", m.corps),
    }
}

fn libelle_nature(nature: &str) -> &'static str {
    if nature == "delegues" {
        "Délégués"
    } else {
        "Classe"
    }
}

/// Résumé d'une ligne de la liste.
fn etiquettes(f: &FilClasse) -> String {
    let mut v = vec![format!("{} {}", libelle_nature(&f.nature), f.classe)];
    if f.non_lus > 0 {
        v.push(if f.non_lus == 1 {
            "1 non lu".into()
        } else {
            format!("{} non lus", f.non_lus)
        });
    }
    if f.signalements > 0 {
        v.push(format!("{} signalement(s) à traiter", f.signalements));
    }
    if f.quitte {
        v.push("quitté".into());
    }
    if f.clos {
        v.push("clos".into());
    }
    if f.muet {
        v.push("en sourdine".into());
    }
    v.join(" · ")
}

#[component]
pub fn PageFilsClasse() -> impl IntoView {
    let fils = LocalResource::new(|| async { session::client().fils_classe().await });
    let ouvrables =
        LocalResource::new(|| async { session::client().fils_classe_ouvrables().await });
    relire_toutes_les(30, Callback::new(move |_| fils.refetch()));
    view! {
        <Title text="Fils de classe"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Fils de classe et de délégués".to_string()
            sous_titre="Des échanges collectifs animés par un adulte. Les familles n'y ont aucun accès.".to_string()
        />
        {move || match fils.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des fils…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fils.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun fil de classe pour le moment"/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="msg-liste">{l.into_iter().map(|f| view! {
                    <li class="msg-ligne" class:msg-ligne--non-lu=f.non_lus != 0>
                        <a class="msg-ligne__lien" href=format!("{BASE}/{}", f.id)>
                            <span class="msg-ligne__principal">
                                <span class="msg-ligne__sujet">{f.titre.clone()}</span>
                                <span class="msg-ligne__detail">{etiquettes(&f)}</span>
                                <span class="msg-ligne__detail">{f.extrait.clone().unwrap_or_default()}</span>
                            </span>
                        </a>
                    </li>
                }).collect_view()}</ul>
            }.into_any(),
        }}
        {move || ouvrables.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! { <Ouvrir classes=l/> })}
    }
}

#[component]
fn Ouvrir(classes: Vec<ClasseOuvrableFil>) -> impl IntoView {
    let aller = use_navigate();
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let classe = RwSignal::new(String::new());
    let nature = RwSignal::new("classe".to_string());
    let titre = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir une classe".to_string()))
            .chain(
                classes
                    .iter()
                    .map(|c| (c.classe_id.to_string(), c.libelle.clone())),
            )
            .collect();
    // Ce qui existe déjà pour la classe choisie, et le nombre de délégués : on le dit avant d'envoyer.
    let conseil = move || {
        let id = classe.get().parse::<Uuid>().ok()?;
        let c = classes.iter().find(|c| c.classe_id == id)?.clone();
        let existant = if nature.get() == "delegues" {
            c.fil_delegues_id
        } else {
            c.fil_classe_id
        };
        Some(match existant {
            Some(f) => view! { <p>"Ce fil est déjà ouvert : "<a href=format!("{BASE}/{f}")>"y aller"</a></p> }.into_any(),
            None if nature.get() == "delegues" && c.delegues == 0 => view! {
                <p>"Aucun délégué n'est encore enregistré pour cette classe : seuls les adultes liront le fil."</p>
            }.into_any(),
            None => ().into_any(),
        })
    };
    let envoyer = move || {
        let Ok(c) = classe.get_untracked().parse::<Uuid>() else {
            ecriture.erreur.set(Some("Choisissez une classe.".into()));
            return;
        };
        let m = message.get_untracked().trim().to_string();
        if m.is_empty() {
            ecriture
                .erreur
                .set(Some("Écrivez un premier message.".into()));
            return;
        }
        let (n, t) = (nature.get_untracked(), titre.get_untracked());
        let aller = aller.clone();
        ecriture.lancer(async move {
            let id = session::client()
                .fils_classe_ouvrir(c, &n, t.trim(), &m)
                .await?;
            aller(&format!("{BASE}/{id}"), Default::default());
            Ok("Fil ouvert.".to_string())
        });
    };
    view! {
        <form class="msg-nouveau carte" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
            <h2 class="msg-reponse__titre">"Ouvrir un fil"</h2>
            <Selection id="fc-classe" libelle="Classe" valeur=classe options=options desactive=occupe/>
            <Selection id="fc-nature" libelle="Avec" valeur=nature options=vec![
                ("classe".to_string(), "Toute la classe".to_string()),
                ("delegues".to_string(), "Les délégués".to_string()),
            ] desactive=occupe/>
            {conseil}
            <ChampTexte id="fc-titre" libelle="Titre (facultatif)" valeur=titre desactive=occupe/>
            <ZoneTexte id="fc-message" libelle="Premier message" valeur=message desactive=occupe/>
            {move || ecriture.erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
            <div class="msg-nouveau__actions"><Bouton soumettre=true en_cours=occupe>"Ouvrir et envoyer"</Bouton></div>
        </form>
    }
}

/// Taille d'un lot de messages servi par le serveur.
const LOT: usize = 60;

#[component]
pub fn PageFilClasse() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| params.with(|p| p.get("id").and_then(|s| s.parse::<Uuid>().ok())));
    view! {
        {move || match id.get() {
            Some(id) => view! { <Fil id=id/> }.into_any(),
            None => view! { <EtatVide titre="Fil introuvable"/> }.into_any(),
        }}
    }
}

#[component]
fn Fil(id: Uuid) -> impl IntoView {
    let detail =
        LocalResource::new(move || async move { session::client().fils_classe_detail(id).await });
    // Le serveur sert les 60 derniers messages ; « plus anciens » ajoute un lot, gardé aux relectures suivantes.
    let lots = RwSignal::new(1usize);
    let messages = LocalResource::new(move || {
        let voulus = lots.get();
        async move {
            let api = session::client();
            let mut l = api.fils_classe_messages(id, None).await?;
            let mut encore = l.len() >= LOT;
            for _ in 1..voulus {
                let Some(premier) = l.first().filter(|_| encore).map(|m| m.id) else {
                    break;
                };
                let mut avant = api.fils_classe_messages(id, Some(premier)).await?;
                encore = avant.len() >= LOT;
                avant.append(&mut l);
                l = avant;
            }
            // Ouvrir vaut lire ; un échec sera retenté à la relecture suivante.
            let _ = api.fils_classe_lu(id).await;
            Ok::<_, ent_web_api::ApiError>((l, encore))
        }
    });
    relire_toutes_les(15, Callback::new(move |_| messages.refetch()));
    let recharger = Callback::new(move |_| {
        detail.refetch();
        messages.refetch();
    });
    view! {
        <Title text="Fil de classe"/>
        <div class="msg-badges">
            <LienBouton href=BASE variante=Variante::Secondaire>"Tous les fils"</LienBouton>
        </div>
        {move || detail.get().map(|d| match d {
            Ok(d) => view! { <Corps detail=d messages=messages lots=lots recharger=recharger/> }.into_any(),
            Err(e) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
        })}
    }
}

#[component]
fn Corps(
    detail: DetailFilClasse,
    messages: LocalResource<Result<(Vec<MessageFilClasse>, bool), ent_web_api::ApiError>>,
    lots: RwSignal<usize>,
    recharger: Callback<()>,
) -> impl IntoView {
    let id = detail.fil.id;
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let texte = RwSignal::new(String::new());
    // Un identifiant par message rédigé : un second clic ne double pas l'envoi.
    let cle = RwSignal::new(nouvel_id());
    let envoyer = move || {
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() {
            ecriture.erreur.set(Some("Écrivez un message.".into()));
            return;
        }
        let k = cle.get_untracked();
        ecriture.lancer(async move {
            session::client().fils_classe_ecrire(id, k, &t).await?;
            texte.set(String::new());
            cle.set(nouvel_id());
            Ok("Message envoyé.".to_string())
        });
    };
    let moderer = detail.peut_moderer;
    let (muet, quitte, ouvertes, clos) = (
        detail.fil.muet,
        detail.fil.quitte,
        detail.fil.reponses_ouvertes,
        detail.fil.clos,
    );
    let noms = detail
        .participants
        .iter()
        .map(|p| {
            if p.animateur {
                format!("{} (anime)", p.nom)
            } else {
                p.nom.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let nombre = detail.participants.len();
    view! {
        <EnTetePage
            surtitre=format!("{} {}", libelle_nature(&detail.fil.nature), detail.fil.classe)
            titre=detail.fil.titre.clone()
            sous_titre=detail.mention.clone()
        />
        <details>
            <summary>{format!("Participants ({nombre})")}</summary>
            <p>{noms}</p>
        </details>
        <div class="msg-badges">
            <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().fils_classe_sourdine(id, !muet).await?;
                    Ok("Préférence enregistrée.".to_string())
                });
            })>{if muet { "Réactiver les avis" } else { "Mettre en sourdine" }}</Bouton>
            {detail.peut_quitter.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().fils_classe_presence(id, !quitte).await?;
                        Ok(if quitte { "Vous avez rejoint le fil." } else { "Vous avez quitté le fil." }.to_string())
                    });
                })>{if quitte { "Revenir dans le fil" } else { "Quitter le fil" }}</Bouton>
            })}
            {(moderer && !clos).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().fils_classe_reponses(id, !ouvertes).await?;
                        Ok("Réglage enregistré.".to_string())
                    });
                })>{if ouvertes { "Passer en lecture seule" } else { "Autoriser les réponses" }}</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().fils_classe_clore(id).await?;
                        Ok("Fil clos.".to_string())
                    });
                })>"Clore le fil"</Bouton>
            })}
        </div>
        {move || ecriture.erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
        {(!quitte).then(|| view! {
            <Transition fallback=|| view! { <Squelette lignes=4 libelle="Chargement des messages…"/> }>
                {move || messages.get().map(|r| match r {
                    Ok((l, encore)) => view! {
                        {encore.then(|| view! {
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| lots.update(|n| *n += 1))>
                                "Voir les messages plus anciens"
                            </Bouton>
                        })}
                        <ol class="msg-fil" aria-label="Messages">
                            {l.into_iter().map(|m| view! { <Bulle m=m moderer=moderer ecriture=ecriture/> }).collect_view()}
                        </ol>
                    }.into_any(),
                    Err(e) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                })}
            </Transition>
        })}
        {match detail.raison_lecture_seule.clone() {
            Some(r) => view! { <p role="status">{r}</p> }.into_any(),
            None => view! {
                <form on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
                    <ZoneTexte id="fc-reponse" libelle="Votre message" valeur=texte desactive=occupe/>
                    <Bouton soumettre=true en_cours=occupe>"Envoyer"</Bouton>
                </form>
            }.into_any(),
        }}
    }
}

#[component]
fn Bulle(m: MessageFilClasse, moderer: bool, ecriture: Ecriture) -> impl IntoView {
    let id = m.id;
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let motif = RwSignal::new("moquerie".to_string());
    let de_qui = if m.auteur_eleve {
        format!("{} (élève)", m.auteur)
    } else {
        m.auteur.clone()
    };
    let signales = m
        .signalements
        .iter()
        .map(|c| libelle_motif(c))
        .collect::<Vec<_>>()
        .join(", ");
    let peut_retirer = !m.retire && (moderer || m.de_moi);
    let peut_signaler = !m.retire && !m.de_moi;
    view! {
        <li class="msg-bulle" class:msg-bulle--moi=m.de_moi>
            <p class="msg-bulle__entete">{format!("{de_qui} · {}", date_heure_paris(m.cree_le))}</p>
            <p>{texte_message(&m)}</p>
            {(!m.signalements.is_empty()).then(|| view! {
                <p role="status">{format!("Signalé : {signales}")}</p>
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().fils_classe_classer_signalements(id).await?;
                        Ok("Signalement classé.".to_string())
                    });
                })>{if m.retire { "Classer le signalement" } else { "Laisser le message" }}</Bouton>
            })}
            {(peut_retirer || peut_signaler).then(|| view! {
                <details>
                    <summary>"Actions"</summary>
                    {peut_retirer.then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().fils_classe_retirer(id).await?;
                                Ok("Message retiré.".to_string())
                            });
                        })>"Retirer"</Bouton>
                    })}
                    {peut_signaler.then(|| view! {
                        <Selection
                            id=format!("fc-motif-{id}")
                            libelle="Motif"
                            valeur=motif
                            options=options_motifs()
                            desactive=occupe
                        />
                        <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| {
                            let m = motif.get_untracked();
                            ecriture.lancer(async move {
                                session::client().fils_classe_signaler(id, &m).await?;
                                Ok("Message signalé aux adultes du fil.".to_string())
                            });
                        })>"Signaler"</Bouton>
                    })}
                </details>
            })}
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_motifs_et_natures_ont_un_libelle() {
        assert_eq!(libelle_motif("menace"), "Menace");
        assert_eq!(libelle_motif("inconnu"), "Autre");
        assert_eq!(libelle_nature("delegues"), "Délégués");
        assert_eq!(libelle_nature("classe"), "Classe");
    }

    #[test]
    fn un_message_retire_garde_ses_mots_pour_l_adulte_seulement() {
        // La fixture partagée avec les applis : un message signalé puis retiré, vu par un adulte.
        let f: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../../contrat/mobile/messagerie_classes/messages.json"
        ))
        .unwrap();
        let mut l: Vec<MessageFilClasse> = serde_json::from_value(f["corps"].clone()).unwrap();
        let mut m = l.remove(0);
        assert_eq!(
            texte_message(&m),
            "Message retiré ; il disait : Texte signalé"
        );
        m.corps = String::new();
        assert_eq!(texte_message(&m), "Message retiré.");
    }
}
