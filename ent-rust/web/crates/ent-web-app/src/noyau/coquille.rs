//! Coquille authentifiée : charge la personne connectée une seule fois, protège les
//! pages, construit la navigation selon les droits, gère la déconnexion (y compris
//! dans les autres onglets) et la reconnexion rapide quand la session expire.

use ent_web_api::{ApiError, MoiSecurite};
use ent_web_ui::{Coquille, DroitsEnAttente, Identite};
use leptos::prelude::*;
use leptos_router::components::Outlet;
use leptos_router::hooks::{use_location, use_navigate};

use super::acces_inclusion::AccesInclusion;
use super::droits::{droits_du_role, libelle_role, Droits};
use super::droits_moteur::DroitsMoteur;
use super::navigation;
use super::non_lus::{self, NonLus};
use super::portail;
use super::portee::{self, Portee};
use super::reconnexion::{self, BandeauExpiration, ReconnexionRapide};
use super::session::{self, ContexteSession, SuiteDiffusion};
use crate::modules::aide::AideEcran;
use crate::modules::connexion::config_connexion;
use crate::modules::etat_service::BandeauEtatService;
use crate::modules::ia::PanneauAssistant;
use crate::modules::mise_en_service::{BandeauModule, PorteFermee};
use crate::modules::palette::Palette;

/// Droits de la personne connectée (aucun tant que `/auth/me` n'a pas répondu).
pub fn use_droits() -> Signal<Droits> {
    let ctx = session::use_session();
    let moteur = use_droits_moteur();
    Signal::derive(move || {
        let mut droits = ctx
            .moi
            .get()
            .and_then(Result::ok)
            .map(|m| droits_du_role(&m.role))
            .unwrap_or_default();
        // Un rôle créé par l'établissement qui a reçu « traiter les justificatifs » voit les mêmes gestes.
        droits.trancher_justificatif |=
            droits.personnel && moteur.get().a_etablissement("absences.justifier");
        droits
    })
}

/// Capacités dans l'inclusion (sonde du serveur) ; vides hors de la coquille ou tant que la sonde n'a pas répondu.
pub fn use_acces_inclusion() -> Signal<AccesInclusion> {
    use_context::<Signal<AccesInclusion>>()
        .unwrap_or_else(|| Signal::derive(AccesInclusion::default))
}

/// Droits effectifs du moteur (rôles paramétrés compris) ; vides hors de la coquille ou tant
/// que `/roles/mes-droits` n'a pas répondu. Affichage seulement : le serveur décide.
pub fn use_droits_moteur() -> Signal<DroitsMoteur> {
    use_context::<Signal<DroitsMoteur>>().unwrap_or_else(|| Signal::derive(DroitsMoteur::default))
}

#[component]
pub fn AppCoquille() -> impl IntoView {
    let navigate = use_navigate();
    let location = use_location();
    // LocalResource (non sérialisée) : lue hors <Suspense/>, un Resource provoquerait
    // l'avertissement Leptos et des erreurs d'hydratation.
    let config = LocalResource::new(|| async { config_connexion().await });

    let chemin_complet = move || {
        session::chemin_complet(
            &location.pathname.get_untracked(),
            &location.search.get_untracked(),
        )
    };

    // Ancien jeton `localStorage` (avant A6) : effacé et révoqué (navigateur seulement).
    Effect::new(move |_| session::purger_ancien_jeton());

    // Reconnexion rapide : échéances de la session, fenêtre par-dessus la page.
    let reco = reconnexion::fournir();

    // Une seule requête `/auth/me` : identité + portée et niveau de la session.
    let securite = RwSignal::new(None::<MoiSecurite>);
    let moi = LocalResource::new(move || async move {
        let m = session::client().moi_securite().await?;
        let identite = m.identite();
        securite.set(Some(m));
        Ok(identite)
    });
    provide_context(ContexteSession { moi, securite });

    // Passkey obligatoire non enrôlée : écran d'enrôlement, sans autre chemin.
    let en_enrolement = Memo::new(move |_| {
        securite.with(|s| {
            s.as_ref()
                .is_some_and(|m| Portee::depuis(&m.portee) == Portee::Enrolement)
        })
    });
    {
        let navigate = navigate.clone();
        Effect::new(move |_| {
            let portee = if en_enrolement.get() {
                Portee::Enrolement
            } else {
                Portee::Complete
            };
            if let Some(cible) = portee::decision_redirection(portee, &location.pathname.get()) {
                navigate(cible, Default::default());
            }
        });
    }

    // Pas de session (premier chargement) : connexion, puis retour ici. Session perdue
    // pendant l'usage (identité déjà connue) : fenêtre de reconnexion, la page reste.
    {
        let navigate = navigate.clone();
        Effect::new(move |_| {
            if let Some(Err(ApiError::NonConnecte)) = moi.get() {
                if securite.get_untracked().is_some() {
                    reco.ouvrir();
                } else {
                    navigate(
                        &session::adresse_connexion(&chemin_complet()),
                        Default::default(),
                    );
                }
            }
        });
    }

    // Identité connue : on demande au serveur le temps restant (une fois), et on prévient
    // les autres onglets qu'une session est ouverte pour cette personne.
    Effect::new(move |deja: Option<bool>| {
        let connue = securite.with(Option::is_some);
        reco.connue.set(connue);
        if connue && deja != Some(true) {
            reco.rafraichir();
        }
        connue
    });

    // Autres onglets : déconnexion, autre compte, reconnexion de la même personne.
    {
        let navigate = navigate.clone();
        session::ecouter(Some(std::rc::Rc::new(move |m| {
            let utilisateur = securite.get_untracked().map(|s| s.user_id);
            match session::suite_message(m, utilisateur) {
                SuiteDiffusion::Ignorer => {}
                SuiteDiffusion::Deconnexion => {
                    navigate("/web/connexion?fin=autre-onglet", Default::default());
                }
                // Autre compte ailleurs : on repart de zéro (identité, droits, données).
                SuiteDiffusion::Recharger => {
                    #[cfg(target_arch = "wasm32")]
                    let _ = window().location().reload();
                }
                SuiteDiffusion::Rouvrir => {
                    if reco.ouverte.get_untracked() {
                        reco.ouverte.set(false);
                        reco.version.update(|v| *v += 1);
                    }
                    reco.rafraichir();
                }
            }
        })));
        on_cleanup(|| session::ecouter(None));
    }

    // Après chaque changement de page : focus sur <main> et annonce du titre.
    #[cfg(target_arch = "wasm32")]
    {
        let chemin = Memo::new(move |_| location.pathname.get());
        Effect::new(move |precedent: Option<()>| {
            chemin.track();
            if precedent.is_some() {
                apres_navigation();
            }
        });
    }

    let droits = Signal::derive(move || {
        moi.get()
            .and_then(Result::ok)
            .map(|m| droits_du_role(&m.role))
            .unwrap_or_default()
    });
    // Langue, poste partagé et mesure (socle 29) : une requête après l'identité.
    let portail = {
        let chemin = Memo::new(move |_| location.pathname.get());
        let connue =
            Signal::derive(move || moi.get().is_some_and(|m| m.is_ok()) && !en_enrolement.get());
        portail::fournir(connue, chemin)
    };
    // Droits effectifs (moteur D-017) : une requête après l'identité ; un échec laisse la
    // navigation du profil de base (le serveur reste l'autorité).
    let droits_res = LocalResource::new(move || {
        let connue = moi.get().is_some_and(|m| m.is_ok());
        async move {
            if connue {
                Some(session::client().mes_droits().await.ok())
            } else {
                None
            }
        }
    });
    provide_context(DroitsEnAttente(Signal::derive(move || {
        !matches!(droits_res.get(), Some(Some(_)))
    })));
    let moteur = Signal::derive(move || {
        droits_res
            .get()
            .flatten()
            .flatten()
            .map(DroitsMoteur::new)
            .unwrap_or_default()
    });
    provide_context(moteur);
    // Capacités dans l'inclusion (socle 35) : une requête après l'identité ; un échec = pas d'entrée de menu.
    let inclusion_res = LocalResource::new(move || {
        let connue = moi.get().is_some_and(|m| m.is_ok());
        async move {
            if connue {
                session::client().inclusion_mes_acces().await.ok()
            } else {
                None
            }
        }
    });
    let acces_inclusion = Signal::derive(move || {
        inclusion_res
            .get()
            .flatten()
            .map(AccesInclusion::new)
            .unwrap_or_default()
    });
    provide_context(acces_inclusion);
    // Messages non lus : lus au chargement, à chaque changement de page et sur demande
    // (la messagerie rafraîchit après lecture ou envoi).
    let version_non_lus = RwSignal::new(0u32);
    let total_non_lus = RwSignal::new(0i64);
    let non_lus_res = LocalResource::new(move || {
        version_non_lus.track();
        let autorise = droits.get().messagerie;
        async move {
            if autorise {
                session::client()
                    .fils_messages()
                    .await
                    .map(|l| non_lus::total_non_lus(&l))
                    .ok()
            } else {
                Some(0)
            }
        }
    });
    Effect::new(move |_| {
        if let Some(Some(n)) = non_lus_res.get() {
            total_non_lus.set(n);
        }
    });
    {
        let chemin = Memo::new(move |_| location.pathname.get());
        Effect::new(move |precedent: Option<()>| {
            chemin.track();
            if precedent.is_some() {
                version_non_lus.update(|v| *v += 1);
            }
        });
    }
    provide_context(NonLus {
        total: total_non_lus,
        rafraichir: Callback::new(move |_| version_non_lus.update(|v| *v += 1)),
    });
    // Enseignant : les écrans du premier degré ne sont proposés que si l'une de ses classes en relève.
    let classes_prof = LocalResource::new(move || {
        let prof = droits.get().mes_classes;
        async move {
            if prof {
                session::client()
                    .mes_classes(crate::noyau::temps::aujourdhui())
                    .await
                    .ok()
            } else {
                None
            }
        }
    });
    let ecole = Signal::derive(move || {
        !droits.get().mes_classes
            || classes_prof.get().flatten().is_some_and(|l| {
                l.iter()
                    .any(|c| navigation::niveau_premier_degre(c.niveau.as_deref()))
            })
    });
    let ecole_seule = Signal::derive(move || {
        droits.get().mes_classes
            && classes_prof.get().flatten().is_some_and(|l| {
                !l.is_empty()
                    && l.iter().all(|c| {
                        c.niveau.is_some() && navigation::niveau_premier_degre(c.niveau.as_deref())
                    })
            })
    });
    // Étudiant de BTS (ou titulaire d'un étudiant mineur) : « Mon BTS » n'est proposé que s'il y a un dossier.
    let dossiers_bts = LocalResource::new(move || {
        let concerne = droits.get().mes_absences || droits.get().portail_famille;
        async move {
            concerne
                && session::client()
                    .bts_moi()
                    .await
                    .is_ok_and(|l| !l.is_empty())
        }
    });
    let livret = LocalResource::new(move || {
        let d = droits.get();
        async move {
            let client = session::client();
            if d.portail_famille || d.mes_absences {
                client.lsl_moi().await.is_ok_and(|l| !l.is_empty())
            } else if d.mes_classes {
                client.lsl_classes().await.is_ok_and(|l| !l.is_empty())
                    || client.lsl_mes_cours().await.is_ok_and(|l| !l.is_empty())
            } else {
                false
            }
        }
    });
    let mes_instances = LocalResource::new(move || {
        droits.track();
        async move {
            let client = session::client();
            client.mes_elections().await.is_ok_and(|l| !l.is_empty())
                || client.mes_seances().await.is_ok_and(|l| !l.is_empty())
        }
    });
    // Étudiant de CPGE : « Mon colloscope » seulement s'il a des colles ou un trinôme.
    let colloscope_cpge = LocalResource::new(move || {
        let concerne = droits.get().mes_absences;
        async move {
            concerne
                && session::client()
                    .cpge_mon_colloscope()
                    .await
                    .is_ok_and(|m| !m.colles.is_empty() || !m.camarades.is_empty())
        }
    });
    // Élève : « Factures » seulement s'il a un compte à payer (le serveur n'en donne qu'à un élève majeur désigné).
    let compte_eleve = LocalResource::new(move || {
        let concerne = droits.get().mes_absences;
        async move {
            concerne
                && session::client()
                    .finances_famille()
                    .await
                    .is_ok_and(|e| !e.comptes.is_empty())
        }
    });
    let bourses_eleve = LocalResource::new(move || {
        let concerne = droits.get().mes_absences;
        async move {
            concerne
                && session::client()
                    .bourses_mes_dossiers()
                    .await
                    .is_ok_and(|l| !l.is_empty())
        }
    });
    let eleve_majeur = LocalResource::new(move || {
        let concerne = droits.get().mes_absences;
        async move { concerne && session::client().moi().await.is_ok_and(|m| m.eleve_majeur) }
    });
    let membre_commission = LocalResource::new(move || {
        let personnel = droits.get().personnel;
        async move {
            personnel
                && session::client()
                    .bourses_mes_fonds_commission()
                    .await
                    .is_ok_and(|l| !l.is_empty())
        }
    });
    let classe_atsem = LocalResource::new(move || {
        let personnel = droits.get().profil_de_base;
        async move {
            personnel
                && session::client()
                    .classes_atsem()
                    .await
                    .is_ok_and(|l| !l.is_empty())
        }
    });
    // Liens de responsabilité déclarés par l'établissement et sans réponse : relus à chaque changement de page.
    let liens_a_confirmer = {
        let chemin = Memo::new(move |_| location.pathname.get());
        LocalResource::new(move || {
            chemin.track();
            async move {
                session::client()
                    .mes_liens_en_attente()
                    .await
                    .map(|l| l.len())
                    .ok()
            }
        })
    };
    let entrees = Signal::derive(move || {
        let mut base = navigation::entrees_avec_moteur(droits.get(), &moteur.get());
        if !ecole.get() {
            base = navigation::sans_premier_degre(base);
        }
        if ecole_seule.get() {
            base = navigation::sans_second_degre(base);
        }
        base = navigation::avec_classe_atsem(base, classe_atsem.get() == Some(true));
        let base = navigation::avec_livret(base, livret.get() == Some(true));
        let base = navigation::avec_mes_instances(base, mes_instances.get() == Some(true));
        let base = navigation::avec_factures_majeur(base, compte_eleve.get() == Some(true));
        let base = navigation::avec_bourses_majeur(base, bourses_eleve.get() == Some(true));
        let base = navigation::avec_informations_majeur(base, eleve_majeur.get() == Some(true));
        let base = navigation::avec_ma_commission(base, membre_commission.get() == Some(true));
        let mut v = navigation::avec_compteur_messages(
            navigation::avec_mon_colloscope(
                navigation::avec_mon_bts(
                    navigation::avec_inclusion(base, &acces_inclusion.get()),
                    dossiers_bts.get() == Some(true),
                ),
                colloscope_cpge.get() == Some(true),
            ),
            total_non_lus.get(),
        );
        v = navigation::avec_liens_a_confirmer(v, liens_a_confirmer.get().flatten().unwrap_or(0));
        // Socle 28 : un module fermé quitte le menu ; qui peut le rouvrir le garde, pour consulter.
        if !moteur.get().a_etablissement("modules.activer") {
            v = navigation::sans_modules_fermes(v, &portail.modules().fermes);
        }
        // Familles et élèves : le menu suit la langue choisie quand la phrase est connue du dictionnaire.
        for e in &mut v {
            e.libelle = portail.traduire(&e.libelle);
        }
        v
    });
    // Personnel et parent à la fois : « Changer d'espace » (PRS-29). Un compte de famille seul n'est pas interrogé.
    let securite = session::use_session().securite;
    let casquettes = LocalResource::new(move || {
        let concerne =
            droits.get().personnel || securite.get().is_some_and(|m| m.casquette == "parent");
        async move {
            concerne
                && session::client()
                    .casquettes()
                    .await
                    .is_ok_and(|l| l.casquettes.len() > 1)
        }
    });
    let liens_compte = Signal::derive(move || {
        navigation::avec_espaces(
            navigation::liens_compte(),
            casquettes.get().unwrap_or(false),
        )
    });
    // Palette de commandes (lot P6) : « Aller à » = la navigation de l'écran + le compte.
    let palette_entrees = Signal::derive(move || {
        let mut v = entrees.get();
        v.extend(liens_compte.get());
        v
    });
    let courant = Signal::derive(move || location.pathname.get());
    let rail = Signal::derive(move || navigation::ecran_de_saisie(&location.pathname.get()));
    let epingles = Signal::derive(navigation::entrees_epinglees);
    let identite = Signal::derive(move || {
        moi.get().and_then(Result::ok).map(|m| Identite {
            nom: m.email.clone(),
            detail: libelle_role(&m.role).to_string(),
        })
    });
    let etablissement = Signal::derive(move || match config.get().and_then(Result::ok) {
        Some(c) if c.labo => "Environnement de test".to_string(),
        _ => String::new(),
    });

    let en_deconnexion = RwSignal::new(false);
    let deconnecter = Callback::new(move |_| {
        if en_deconnexion.get_untracked() {
            return;
        }
        en_deconnexion.set(true);
        session::deconnecter(navigate.clone());
    });
    portail::surveiller_inactivite(portail, deconnecter);

    let etat_modules = Memo::new(move |_| portail.modules());
    let porte_fermee = Memo::new(move |_| {
        portail
            .session
            .with(|s| s.as_ref().and_then(|s| s.porte_fermee.clone()))
    });

    // Pendant la révocation, toute l'interface est démontée : aucune donnée de la
    // personne ni aucun bouton ne reste dans la page (la CSP interdit les styles en
    // ligne, donc pas de simple recouvrement).
    view! {
        {move || {
            if en_deconnexion.get() {
                view! {
                    <main id="contenu" class="connexion" tabindex="-1">
                        <p class="connexion__aide" role="status">"Déconnexion…"</p>
                    </main>
                }
                    .into_any()
            } else {
                view! {
                    <Coquille
                        entrees=entrees
                        courant=courant
                        etablissement=etablissement
                        identite=identite
                        rail=rail
                        liens_pied=liens_compte
                        epingles=epingles
                        on_deconnexion=deconnecter
                    >
                        <div id="annonce-page" class="ui-sr" role="status" aria-live="polite" aria-atomic="true"></div>
                        <BandeauExpiration ctx=reco/>
                        <Palette entrees=palette_entrees moteur=moteur/>
                        <PanneauAssistant moteur=moteur/>
                        {move || (!en_enrolement.get()).then(|| view! {
                            <portail::BandeauAlerte portail=portail chemin=courant/>
                            <BandeauEtatService portail=portail chemin=courant/>
                            <AideEcran chemin=courant/>
                        })}
                        // Session « enrôlement » : aucune page métier ne se charge (redirection en cours).
                        {move || {
                            if en_enrolement.get() {
                                view! { <p role="status">"Redirection vers l'enregistrement de votre passkey…"</p> }
                                    .into_any()
                            } else if let Some(p) = porte_fermee.get() {
                                view! { <PorteFermee message=p.message prevue_le=p.prevue_le on_deconnexion=deconnecter/> }.into_any()
                            } else {
                                view! { <BandeauModule etat=etat_modules chemin=courant/><Outlet/> }.into_any()
                            }
                        }}
                    </Coquille>
                    <ReconnexionRapide ctx=reco securite=securite/>
                }
                    .into_any()
            }
        }}
    }
}

/// Après un changement de page (navigateur uniquement) : donne le focus à `<main>` et
/// annonce le titre de la page dans la région `aria-live` polie `#annonce-page` si elle
/// existe. Le focus n'est pas volé si l'utilisateur est déjà dans la page (par ex. un
/// champ de l'appel qui l'a pris volontairement).
#[cfg(target_arch = "wasm32")]
fn apres_navigation() {
    use leptos::wasm_bindgen::JsCast;
    // Laisse `leptos_meta` mettre à jour `document.title` et la page se dessiner.
    set_timeout(
        move || {
            let doc = document();
            if let Some(main) = doc
                .get_element_by_id("contenu")
                .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let deja_dans_la_page = doc
                    .active_element()
                    .is_some_and(|a| a.id() != "contenu" && main.contains(Some(&a)));
                if !deja_dans_la_page {
                    let _ = main.focus();
                }
            }
            if let Some(zone) = doc.get_element_by_id("annonce-page") {
                zone.set_text_content(Some(&doc.title()));
            }
        },
        std::time::Duration::from_millis(80),
    );
}
