//! Socle 9, lot X8 : connexion avec un compte externe (`/web/connexion/externe`, réglage de la direction, comptes liés).
//! Aucune règle ici : le serveur décide qui peut se lier et se connecter.

use ent_types::sso::{SsoReglage, SsoRetour};
use ent_web_api::sso::SaisieFournisseur;
use ent_web_api::{Connexion, PasskeyChallengeDto};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::{use_navigate, use_query_map};
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::{navigation, session, webauthn};

pub const CHEMIN_RETOUR: &str = "/web/connexion/externe";

/// Le serveur préfixe le `state` d'un parcours de liaison ; lui seul décide, ceci n'oriente que l'appel.
pub fn est_une_liaison(state: &str) -> bool {
    state.starts_with("lier.")
}

fn ouvrir(url: &str) {
    let _ = window().location().set_href(url);
}

/// Boutons de la page de connexion : rien tant que l'établissement n'a pas ouvert la connexion externe.
#[component]
pub fn BoutonsExternes(#[prop(into)] etablissement: Signal<String>) -> impl IntoView {
    let etab = Memo::new(move |_| etablissement.get().trim().parse::<Uuid>().ok());
    let liste = LocalResource::new(move || {
        let e = etab.get();
        async move { session::client().sso_publics(e).await.unwrap_or_default() }
    });
    let erreur = RwSignal::new(None::<String>);
    view! {
        {move || liste.get().filter(|l| !l.is_empty()).map(|l| view! {
            <div class="connexion__separateur" aria-hidden="true"><span>"ou"</span></div>
            {l.into_iter().map(|f| {
                let slug = f.slug.clone();
                view! {
                    <p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            let slug = slug.clone();
                            let e = etab.get_untracked();
                            spawn_local(async move {
                                match session::client().sso_debut(&slug, e).await {
                                    Ok(url) => ouvrir(&url),
                                    Err(e) => erreur.set(Some(e.message_utilisateur())),
                                }
                            });
                        })>{format!("Continuer avec {}", f.libelle)}</Bouton>
                    </p>
                }
            }).collect_view()}
        })}
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

/// Retour du fournisseur : termine la connexion ou la liaison.
#[component]
pub fn PageRetourExterne() -> impl IntoView {
    let query = use_query_map();
    let navigate = use_navigate();
    let erreur = RwSignal::new(None::<String>);
    let defi = RwSignal::new(None::<PasskeyChallengeDto>);
    let parti = StoredValue::new(false);
    let aller = {
        let navigate = navigate.clone();
        move |s: ent_web_api::Session| {
            session::annoncer(session::Message::Ouverte(s.user_id));
            navigate("/web", Default::default());
        }
    };
    let signer = {
        let aller = aller.clone();
        move |d: PasskeyChallengeDto| {
            let aller = aller.clone();
            erreur.set(None);
            spawn_local(async move {
                match webauthn::signer_defi(&d.options).await {
                    Ok(a) => match session::client().connexion_passkey_fin(&d.token, a).await {
                        Ok(s) => aller(s),
                        Err(_) => erreur.set(Some(
                            "La passkey n'a pas été reconnue : recommencez la connexion.".into(),
                        )),
                    },
                    Err(m) => erreur.set(Some(m)),
                }
            });
        }
    };
    Effect::new({
        let signer = signer.clone();
        move |_| {
            // Un seul envoi : le `state` est à usage unique.
            if parti.get_value() {
                return;
            }
            parti.set_value(true);
            let (code, state) = query.with_untracked(|q| (q.get("code"), q.get("state")));
            let (Some(code), Some(state)) = (code, state) else {
                erreur.set(Some("Le fournisseur n'a pas confirmé la connexion.".into()));
                return;
            };
            let liaison = est_une_liaison(&state);
            let retour = SsoRetour { code, state };
            let (navigate, aller, signer) = (navigate.clone(), aller.clone(), signer.clone());
            spawn_local(async move {
                if liaison {
                    match session::client().sso_lier_fin(&retour).await {
                        Ok(()) => navigate(navigation::SECURITE, Default::default()),
                        Err(_) => erreur.set(Some(
                            "La liaison a échoué. Recommencez depuis « Sécurité du compte »."
                                .into(),
                        )),
                    }
                    return;
                }
                match session::client().sso_fin(&retour).await {
                    Ok(Connexion::Ouverte(s)) => aller(s),
                    Ok(Connexion::PasskeyRequise(d)) => {
                        defi.set(Some((*d).clone()));
                        signer(*d);
                    }
                    Err(_) => erreur.set(Some(
                        "Connexion refusée. Si c'est la première fois, connectez-vous autrement puis liez ce compte dans « Sécurité du compte ».".into(),
                    )),
                }
            });
        }
    });
    let signer = StoredValue::new_local(signer);
    view! {
        <Title text="Connexion"/>
        <main id="contenu" class="connexion">
            <h1>"Connexion avec un compte externe"</h1>
            {move || match erreur.get() {
                Some(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
                None => view! { <Squelette lignes=2 libelle="Vérification en cours…"/> }.into_any(),
            }}
            {move || defi.get().filter(|_| erreur.get().is_some()).map(|d| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| signer.with_value(|s| s(d.clone())))>"Réessayer avec ma passkey"</Bouton>
            })}
            <p><a href="/web/connexion">"Revenir à la page de connexion"</a></p>
        </main>
    }
}

/// « Sécurité du compte » : lier ou délier son compte externe.
#[component]
pub fn MesComptesExternes(#[prop(into)] etablissement: Signal<Option<Uuid>>) -> impl IntoView {
    let fournisseurs = LocalResource::new(move || {
        let e = etablissement.get();
        async move { session::client().sso_publics(e).await.unwrap_or_default() }
    });
    let liens = LocalResource::new(|| async {
        session::client().sso_mes_liens().await.unwrap_or_default()
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liens.refetch()));
    let mot_de_passe = RwSignal::new(String::new());
    view! {
        {move || fournisseurs.get().filter(|l| !l.is_empty()).map(|l| {
            let lies = liens.get().unwrap_or_default();
            view! {
                <section class="securite__bloc" aria-labelledby="securite-externe-titre">
                    <h2 id="securite-externe-titre" class="securite__titre">"Comptes externes"</h2>
                    <p>"Après liaison, vous pouvez vous connecter avec ce compte. Votre passkey reste demandée."</p>
                    <RetourEcriture ecriture=ecriture/>
                    {l.iter().any(|f| !lies.contains(&f.slug)).then(|| view! {
                        <ChampTexte id="externe-mdp" libelle="Mot de passe actuel" valeur=mot_de_passe genre="password"
                            autocomplete="current-password" aide="Demandé pour lier un compte : il prouve que c'est bien vous."/>
                    })}
                    <ul>
                        {l.into_iter().map(|f| {
                            let lie = lies.contains(&f.slug);
                            let slug = f.slug.clone();
                            view! {
                                <li>
                                    <span>{f.libelle.clone()}{if lie { " : lié " } else { " : non lié " }}</span>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let slug = slug.clone();
                                        if !lie && mot_de_passe.with_untracked(String::is_empty) {
                                            return ecriture.erreur.set(Some("Saisissez votre mot de passe actuel.".into()));
                                        }
                                        ecriture.lancer(async move {
                                            if lie {
                                                session::client().sso_delier(&slug).await?;
                                                Ok("Compte délié.".to_string())
                                            } else {
                                                let url = session::client().sso_lier(&slug, &mot_de_passe.get_untracked()).await?;
                                                mot_de_passe.set(String::new());
                                                ouvrir(&url);
                                                Ok("Ouverture du fournisseur…".to_string())
                                            }
                                        })
                                    })>{if lie { format!("Délier {}", f.libelle) } else { format!("Lier {}", f.libelle) }}</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }
        })}
    }
}

#[component]
pub fn PageReglageExterne() -> impl IntoView {
    let droits = use_droits();
    view! {
        <Title text="Connexion externe"/>
        <EnTetePage
            surtitre="Établissement".to_string()
            titre="Connexion avec un compte externe".to_string()
            sous_titre="Éteinte par défaut. Aucun compte n'est créé ni rattaché tout seul : chacun lie le sien une fois connecté.".to_string()
        />
        {move || if droits.get().gerer_securite {
            view! { <Reglage/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à la direction."/> }.into_any()
        }}
    }
}

#[component]
fn Reglage() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let reglage = LocalResource::new(move || {
        version.get();
        async { session::client().sso_reglage().await }
    });
    let fournisseurs = LocalResource::new(move || {
        version.get();
        async { session::client().sso_fournisseurs().await }
    });
    let definir = move |r: SsoReglage| {
        ecriture.lancer(async move {
            session::client().sso_reglage_definir(&r).await?;
            Ok("Réglage enregistré.".to_string())
        })
    };
    let slug = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let issuer = RwSignal::new(String::new());
    let client_id = RwSignal::new(String::new());
    let secret = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let origine = window().location().origin().unwrap_or_default();
        let f = SaisieFournisseur {
            slug: slug.get_untracked(),
            libelle: libelle.get_untracked(),
            issuer: issuer.get_untracked(),
            client_id: client_id.get_untracked(),
            client_secret: secret.get_untracked(),
            redirect_uri: Some(format!("{origine}{CHEMIN_RETOUR}")),
        };
        ecriture.lancer(async move {
            session::client().sso_fournisseur_definir(&f).await?;
            secret.set(String::new());
            Ok("Fournisseur enregistré.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match reglage.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/> }.into_any(),
            Some(Ok(r)) => view! {
                <section class="fgc-section" aria-labelledby="sso-ouverture">
                    <h2 id="sso-ouverture" class="vs-section-titre">"Ouverture"</h2>
                    <label>
                        <input type="checkbox" prop:checked=r.actif on:change=move |ev| definir(SsoReglage { actif: event_target_checked(&ev), ..r })/>
                        " Autoriser la connexion avec un compte externe"
                    </label>
                    <label>
                        <input type="checkbox" prop:checked=r.passkey_personnel on:change=move |ev| definir(SsoReglage { passkey_personnel: event_target_checked(&ev), ..r })/>
                        " Exiger une passkey du personnel pour l'utiliser (direction, administration et santé : toujours)"
                    </label>
                </section>
            }.into_any(),
        }}
        <section class="fgc-section" aria-labelledby="sso-liste">
            <h2 id="sso-liste" class="vs-section-titre">"Fournisseurs"</h2>
            {move || match fournisseurs.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fournisseurs.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun fournisseur.".to_string()/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|f| {
                            let s = f.slug.clone();
                            view! {
                                <li>
                                    {format!("{} ({}), retour : {} ", f.libelle, f.issuer, f.redirect_uri)}
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let s = s.clone();
                                        ecriture.lancer(async move {
                                            session::client().sso_fournisseur_supprimer(&s).await?;
                                            Ok("Fournisseur supprimé : les liaisons avec lui sont effacées.".to_string())
                                        })
                                    })>{format!("Supprimer {}", f.libelle)}</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <Rattachements/>
        <section class="fgc-section" aria-labelledby="sso-ajout">
            <h2 id="sso-ajout" class="vs-section-titre">"Ajouter ou modifier un fournisseur"</h2>
            <p>{format!("Chez le fournisseur, déclarez l'adresse de retour : votre adresse ScolIA suivie de {CHEMIN_RETOUR}.")}</p>
            <form class="fgc-formulaire" on:submit=envoyer novalidate=true>
                <ChampTexte id="sso-slug" libelle="Code court (sans espace)" valeur=slug/>
                <ChampTexte id="sso-libelle" libelle="Nom affiché sur le bouton" valeur=libelle/>
                <ChampTexte id="sso-issuer" libelle="Adresse de l'émetteur (issuer, en https)" valeur=issuer/>
                <ChampTexte id="sso-client" libelle="Identifiant client" valeur=client_id/>
                <ChampTexte id="sso-secret" libelle="Secret client" valeur=secret genre="password" autocomplete="off"/>
                <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton></div>
            </form>
        </section>
    }
}

fn libelle_refus(motif: &str) -> &'static str {
    match motif {
        "inconnu" => "compte externe non lié",
        "suspendu" => "rattachement suspendu",
        "non_permis" => "compte non autorisé à se connecter ainsi",
        _ => "réponse du fournisseur refusée",
    }
}

/// ITP-77, ITP-81, ITP-135 : comptes liés et connexions refusées.
#[component]
fn Rattachements() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liens = LocalResource::new(move || {
        version.get();
        async { session::client().sso_liens().await }
    });
    let refus = LocalResource::new(move || {
        version.get();
        async { session::client().sso_refus().await }
    });
    let motif = RwSignal::new(String::new());
    view! {
        <section class="fgc-section" aria-labelledby="sso-liens">
            <h2 id="sso-liens" class="vs-section-titre">"Comptes liés"</h2>
            <p>"Suspendre, révoquer ou couper ferme les sessions de la personne. Ces gestes demandent une connexion par passkey de moins de 15 minutes. Un rattachement suspendu ne peut pas être relié à nouveau par la personne ; un rattachement révoqué le peut."</p>
            <ChampTexte id="sso-motif" libelle="Motif (pour suspendre, révoquer ou couper)" valeur=motif/>
            <RetourEcriture ecriture=ecriture/>
            {move || match liens.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liens.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun compte lié.".to_string()/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|c| {
                            let (lien, compte) = (c.id, c.user_id);
                            let suspendu = c.suspendu_le.is_some();
                            let geste = move |g: &'static str| Callback::new(move |_| ecriture.lancer(async move {
                                let m = motif.get_untracked();
                                if g == "couper" {
                                    session::client().sso_couper(compte, &m).await?;
                                } else {
                                    session::client().sso_lien_geste(lien, g, &m).await?;
                                }
                                Ok("Fait.".to_string())
                            }));
                            view! {
                                <li>
                                    <span>{format!("{} : {}{} ", c.personne, c.fournisseur,
                                        c.motif.map(|m| format!(" (suspendu : {m})")).unwrap_or_default())}</span>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                                        on_click=geste(if suspendu { "reactiver" } else { "suspendre" })>
                                        {if suspendu { "Réactiver" } else { "Suspendre" }}
                                    </Bouton>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=geste("revoquer")>"Révoquer"</Bouton>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=geste("couper")>"Couper tous ses comptes externes"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="fgc-section" aria-labelledby="sso-refus">
            <h2 id="sso-refus" class="vs-section-titre">"Connexions refusées"</h2>
            {move || match refus.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| refus.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune connexion refusée.".to_string()/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|r| view! {
                            <li>{format!("{} : {}, {}{}.", r.le.format("%d/%m/%Y %H:%M"), r.fournisseur, libelle_refus(&r.motif),
                                r.personne.map(|p| format!(" ({p})")).unwrap_or_default())}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_prefixe_oriente_vers_la_liaison() {
        assert!(est_une_liaison("lier.abc"));
        assert!(!est_une_liaison("abc"));
    }
}
