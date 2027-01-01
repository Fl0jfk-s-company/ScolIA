//! **Mise en sûreté** (`/web/surete`, socle 14, AC4) : déclencher une alerte (réelle ou exercice), suivre qui est à
//! l'abri, pointer, lever.

use ent_types::accueil::{AlerteDto, AlerteReglageDto, AlerteSaisieDto, DangerSaisieDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Confirmation, EnTetePage, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::eleve::ChoixEleve;
use super::modele::{libelle, ALERTES};
use crate::noyau::confirmer_passkey::ConfirmerParPasskey;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageSurete() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    // L'alerte que je viens de déclencher, tant que je n'ai pas confirmé ni choisi « Plus tard ».
    let lancee = RwSignal::new(None::<Uuid>);
    let ouverte = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().alerte_ouverte().await }
    });
    view! {
        <Title text="Mise en sûreté"/>
        <EnTetePage
            surtitre="Sûreté".to_string()
            titre="Mise en sûreté".to_string()
            sous_titre="Alerte en cours, personnes à l'abri et élèves à retrouver.".to_string()
        />
        <p class="fin-rangee">
            <a href="/web/surete/exercices">"Exercices de sûreté"</a>" · "
            <a href="/web/surete/registre">"Registre de sécurité et rappels d'exercice"</a>
        </p>
        <p><a href="/web/ppms">"Consignes PPMS"</a></p>
        <RetourEcriture ecriture=ecriture/>
        {move || match ouverte.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ouverte.refetch())/> }.into_any(),
            Some(Ok(None)) => view! { <Declencher ecriture=ecriture lancee=lancee/> }.into_any(),
            Some(Ok(Some(a))) => {
                let id = a.id;
                let exercice = a.exercice;
                view! {
                    <EnCours a=a ecriture=ecriture lancee=lancee/>
                    {exercice.then(|| view! { <AlerteReelle ecriture=ecriture lancee=lancee/> })}
                    <Decisions alerte=id/>
                }.into_any()
            }
        }}
        <Signalements/>
        <ReglageAvis/>
        <p><a href="/web/alertes">"Prévenir les familles (alerte d'urgence)"</a></p>
    }
}

#[component]
fn Declencher(ecriture: Ecriture, lancee: RwSignal<Option<Uuid>>) -> impl IntoView {
    let genre = RwSignal::new("incendie".to_string());
    let exercice = RwSignal::new(true);
    let confirmer = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let b = AlerteSaisieDto {
            kind: genre.get_untracked(),
            exercice: exercice.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().declencher_alerte(&b).await.map(|a| {
                lancee.set(Some(a.id));
                "Alerte déclenchée.".to_string()
            })
        });
    });
    view! {
        <section aria-labelledby="sur-declencher">
            <h2 id="sur-declencher" class="vs-section-titre">"Déclencher"</h2>
            <div class="dis-ligne">
                <Selection id="sur-kind" libelle="Nature" valeur=genre
                    options={ALERTES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <Case id="sur-exercice" libelle="Ceci est un exercice" coche=exercice/>
            </div>
            {move || (exercice.get() && matches!(genre.get().as_str(), "intrusion" | "confinement")).then(|| view! {
                <p>"Cet exercice demande quatre préalables : "<a href="/web/surete/exercices">"lancez-le depuis sa fiche"</a>"."</p>
            })}
            <div class="dis-actions">
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| confirmer.set(true))>
                    {move || if exercice.get() { "Déclencher un exercice" } else { "Déclencher une alerte réelle" }}
                </Bouton>
            </div>
            <Confirmation ouvert=confirmer id="sur-confirmer" titre="Déclencher l'alerte ?"
                message="Vérifiez la nature et la case « exercice » avant de confirmer."
                libelle_confirmer="Déclencher" danger=true on_confirmer=envoyer/>
        </section>
    }
}

/// Pendant un exercice, une alerte réelle reste possible : elle arrête l'exercice (R-AS14).
#[component]
fn AlerteReelle(ecriture: Ecriture, lancee: RwSignal<Option<Uuid>>) -> impl IntoView {
    let genre = RwSignal::new("intrusion".to_string());
    let confirmer = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let b = AlerteSaisieDto {
            kind: genre.get_untracked(),
            exercice: false,
        };
        ecriture.lancer(async move {
            session::client().declencher_alerte(&b).await.map(|a| {
                lancee.set(Some(a.id));
                "Alerte réelle déclenchée, exercice arrêté.".to_string()
            })
        });
    });
    view! {
        <section aria-labelledby="sur-reelle">
            <h2 id="sur-reelle" class="vs-section-titre">"Ce n'est plus un exercice"</h2>
            <div class="dis-ligne">
                <Selection id="sur-reelle-kind" libelle="Nature" valeur=genre
                    options={ALERTES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| confirmer.set(true))>
                    "Déclencher une alerte réelle"
                </Bouton>
            </div>
            <Confirmation ouvert=confirmer id="sur-reelle-confirmer" titre="Alerte réelle ?"
                message="L'exercice s'arrête et l'alerte réelle part immédiatement."
                libelle_confirmer="Déclencher" danger=true on_confirmer=envoyer/>
        </section>
    }
}

#[component]
fn EnCours(a: AlerteDto, ecriture: Ecriture, lancee: RwSignal<Option<Uuid>>) -> impl IntoView {
    let id = a.id;
    // Le pointage recharge les seuls comptages ; la levée, elle, recharge la page entière.
    let version = RwSignal::new(0u32);
    let pointage = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let presents = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let p = session::client().presents_alerte().await?;
            let noms = if p.a_chercher.is_empty() {
                Vec::new()
            } else {
                let ids: Vec<Uuid> = p.a_chercher.iter().copied().take(200).collect();
                session::client().messagerie_libelles_eleves(&ids).await?
            };
            Ok::<_, ent_web_api::ApiError>((p, noms))
        }
    });
    let lever_ouvert = RwSignal::new(false);
    let lever = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .lever_alerte(id)
                .await
                .map(|_| "Alerte levée.".to_string())
        })
    });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let pointer = move |statut: &'static str| {
        let Some((e, nom)) = eleve.get_untracked() else {
            pointage
                .erreur
                .set(Some("Choisissez l'élève à pointer.".into()));
            return;
        };
        pointage.lancer(async move {
            session::client().pointer_alerte(e, statut).await?;
            Ok(format!("{nom} pointé."))
        });
    };
    view! {
        <Alerte niveau=Niveau::Erreur titre=format!("{}{}", libelle(&ALERTES, &a.kind), if a.exercice { " (exercice)" } else { "" })>
            {format!("Déclenchée le {}.", a.declenchee_le.with_timezone(&chrono::Local).format("%d/%m à %H:%M"))}
        </Alerte>
        {(lancee.get_untracked() == Some(id)).then(|| view! { <ConfirmerAuteur id=id lancee=lancee/> })}
        {move || match presents.get() {
            None => view! { <Squelette lignes=4 libelle="Comptage des présents…"/> }.into_any(),
            // Hors cellule de crise : pas de « Accès refusé » au milieu d'une alerte, seulement ce qu'il y a à faire.
            Some(Err(e @ ApiError::Interdit(_))) if !e.est_enrolement_requis() => view! {
                <p>"Le décompte des présents est tenu par la cellule de crise. Suivez la consigne d'alerte."</p>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| presents.refetch())/> }.into_any(),
            Some(Ok((p, noms))) => view! {
                <p>{format!(
                    "{} élève(s) en classe, {} interne(s), {} visiteur(s), {} à l'abri, {} à chercher.",
                    p.eleves_en_classe, p.internes, p.visiteurs, p.en_securite, p.a_chercher.len()
                )}</p>
                // Au-delà de 200, ou hors de la portée du lecteur, les noms manquent : le dire, jamais raccourcir en silence.
                {(noms.len() < p.a_chercher.len()).then(|| view! {
                    <p role="status"><strong>{format!(
                        "{} élève(s) à chercher ne sont pas nommés ci-dessous : demandez la liste complète à la vie scolaire.",
                        p.a_chercher.len() - noms.len()
                    )}</strong></p>
                })}
                <ul aria-label="Élèves à chercher">
                    {noms.into_iter().map(|n| view! { <li>{n.label}</li> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| presents.refetch())>"Actualiser"</Bouton>
        </div>
        <section aria-labelledby="sur-pointer">
            <h2 id="sur-pointer" class="vs-section-titre">"Pointer un élève"</h2>
            <RetourEcriture ecriture=pointage/>
            <ChoixEleve id="sur-eleve" choisi=eleve/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| pointer("en_securite"))>"À l'abri"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| pointer("manquant"))>"Manquant"</Bouton>
            </div>
        </section>
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lever_ouvert.set(true))>"Lever l'alerte"</Bouton>
        </div>
        <Confirmation ouvert=lever_ouvert id="sur-lever" titre="Lever l'alerte ?"
            message="La levée met fin au pointage de cette alerte." libelle_confirmer="Lever" on_confirmer=lever/>
    }
}

/// Bloc réservé à d'autres profils : on le masque plutôt que d'afficher un refus au milieu de l'écran d'alerte.
fn reserve<T>(lu: Option<Result<T, ApiError>>) -> bool {
    matches!(lu, Some(Err(e @ ApiError::Interdit(_))) if !e.est_enrolement_requis())
}

/// Signaux des témoins encore ouverts.
#[component]
fn Signalements() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().signalements_danger().await }
    });
    view! {
        <section aria-labelledby="sur-signaux" hidden=move || reserve(liste.get())>
            <h2 id="sur-signaux" class="vs-section-titre">"Dangers signalés"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des signaux…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun signal à traiter."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|d| {
                        let id = d.id;
                        let traiter = Callback::new(move |_| ecriture.lancer(async move {
                            session::client().traiter_danger(id).await.map(|_| "Signal traité.".to_string())
                        }));
                        view! {
                            <li>
                                {format!(
                                    "{} : {}, signalé par {} à {}. ",
                                    libelle(&ALERTES, &d.kind), d.lieu, d.auteur,
                                    d.signale_le.with_timezone(&chrono::Local).format("%H:%M"),
                                )}
                                <Bouton variante=Variante::Secondaire on_click=traiter>"Traité"</Bouton>
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Décisions de la cellule de crise, horodatées, jamais modifiées.
#[component]
fn Decisions(alerte: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let texte = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        texte.set(String::new());
        version.update(|v| *v += 1);
    }));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().decisions_alerte(alerte).await }
    });
    let noter = Callback::new(move |_| {
        let t = texte.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .noter_decision_alerte(alerte, &t)
                .await
                .map(|_| "Décision inscrite.".to_string())
        })
    });
    view! {
        <section aria-labelledby="sur-decisions" hidden=move || reserve(liste.get())>
            <h2 id="sur-decisions" class="vs-section-titre">"Décisions de la cellule de crise"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des décisions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ol>{l.into_iter().map(|d| view! {
                        <li>{format!("{} : {} ({})", d.saisie_le.with_timezone(&chrono::Local).format("%H:%M"), d.texte, d.auteur)}</li>
                    }).collect_view()}</ol>
                }.into_any(),
            }}
            <ChampTexte id="sur-decision" libelle="Décision (500 caractères au plus)" valeur=texte/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=noter>"Inscrire"</Bouton>
            </div>
        </section>
    }
}

/// Réglage de l'établissement : prévenir les personnels à l'ouverture et à la levée (coché par défaut).
#[component]
fn ReglageAvis() -> impl IntoView {
    let coche = RwSignal::new(true);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let lu = LocalResource::new(move || async move { session::client().reglage_alerte().await });
    Effect::new(move |_| {
        if let Some(Ok(r)) = lu.get() {
            coche.set(r.prevenir_personnels);
        }
    });
    let enregistrer = Callback::new(move |_| {
        let r = AlerteReglageDto {
            prevenir_personnels: coche.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .regler_alerte(&r)
                .await
                .map(|_| "Réglage enregistré.".to_string())
        })
    });
    view! {
        <section aria-labelledby="sur-reglage" hidden=move || reserve(lu.get())>
            <h2 id="sur-reglage" class="vs-section-titre">"Avis aux personnels"</h2>
            <RetourEcriture ecriture=ecriture/>
            <Case id="sur-prevenir" libelle="Prévenir tous les personnels sur ScolIA quand une alerte s'ouvre ou se lève" coche=coche/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=enregistrer>"Enregistrer"</Bouton>
            </div>
        </section>
    }
}

/// `/web/signaler-danger` : tout personnel signale un danger à la direction.
#[component]
pub fn PageSignalerDanger() -> impl IntoView {
    let genre = RwSignal::new("intrusion".to_string());
    let lieu = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lieu.set(String::new())));
    let envoyer = Callback::new(move |_| {
        let b = DangerSaisieDto {
            kind: genre.get_untracked(),
            lieu: lieu.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .signaler_danger(&b)
                .await
                .map(|_| "Signal envoyé à la direction.".to_string())
        })
    });
    view! {
        <Title text="Signaler un danger"/>
        <EnTetePage
            surtitre="Sûreté".to_string()
            titre="Signaler un danger".to_string()
            sous_titre="La direction est prévenue sur ScolIA. En cas d'urgence, appelez d'abord le 17, le 18 ou le 112.".to_string()
        />
        <p><a href="/web/ppms">"Voir les consignes PPMS"</a></p>
        <RetourEcriture ecriture=ecriture/>
        <div class="dis-ligne">
            <Selection id="dgr-kind" libelle="Nature" valeur=genre
                options={ALERTES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
            <ChampTexte id="dgr-lieu" libelle="Lieu" valeur=lieu/>
        </div>
        <div class="dis-actions">
            <Bouton variante=Variante::Danger on_click=Callback::new(move |_| confirmer.set(true))>"Signaler"</Bouton>
        </div>
        <Confirmation ouvert=confirmer id="dgr-confirmer" titre="Signaler ce danger ?"
            message="La direction reçoit votre nom, la nature et le lieu." libelle_confirmer="Signaler" on_confirmer=envoyer/>
    }
}

/// Après l'envoi, jamais avant : « c'est bien moi ». Facultatif, l'alerte est déjà partie quoi qu'il arrive.
#[component]
fn ConfirmerAuteur(id: Uuid, lancee: RwSignal<Option<Uuid>>) -> impl IntoView {
    let preuve = RwSignal::new(String::new());
    let en_cours = RwSignal::new(false);
    let ferme = RwSignal::new(false);
    // Message annoncé : confirmation faite, ou échec (l'encart reste alors ouvert).
    let message = RwSignal::new(None::<String>);
    let confirmee = RwSignal::new(false);
    let confirmer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if en_cours.get_untracked() || preuve.get_untracked().is_empty() {
            return;
        }
        en_cours.set(true);
        message.set(None);
        let saisie = preuve.get_untracked();
        spawn_local(async move {
            match session::client().confirmer_alerte(id, &saisie).await {
                Ok(()) => {
                    let _ = confirmee.try_set(true);
                    let _ = lancee.try_set(None);
                    let _ = message.try_set(Some("Confirmé : c'est bien vous.".into()));
                }
                Err(_) => {
                    let _ =
                        message.try_set(Some("Non confirmé : l'alerte est bien partie.".into()));
                }
            }
            let _ = preuve.try_set(String::new());
            let _ = en_cours.try_set(false);
        });
    };
    let plus_tard = Callback::new(move |_| {
        ferme.set(true);
        lancee.set(None);
    });
    view! {
        <div aria-live="polite">
            {move || message.get().map(|m| view! { <p><strong>{m}</strong></p> })}
        </div>
        <Show when=move || !ferme.get() && !confirmee.get()>
            <section aria-labelledby="sur-confirmer-auteur">
                <h2 id="sur-confirmer-auteur" class="vs-section-titre">"Confirmer que c'est bien vous"</h2>
                <p>"Facultatif : l'alerte est déjà partie."</p>
                <form on:submit=confirmer novalidate>
                    <ChampTexte id="sur-confirmer-mdp" libelle="Mot de passe actuel" valeur=preuve genre="password"
                        autocomplete="current-password"/>
                    <ConfirmerParPasskey champ=preuve/>
                    <div class="dis-actions">
                        <Bouton soumettre=true variante=Variante::Secondaire en_cours=en_cours>"Confirmer"</Bouton>
                        <Bouton variante=Variante::Discret on_click=plus_tard>"Plus tard"</Bouton>
                    </div>
                </form>
            </section>
        </Show>
    }
}
