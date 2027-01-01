//! Pages publiques, hors coquille : prise de rendez-vous et portes ouvertes, et leur gestion par lien secret.

use ent_web_api::types_accueil_public::*;
use ent_web_api::{ApiError, ClientAccueilPublic, ClientPreinscription};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::{use_location, use_query_map};
use uuid::Uuid;

use super::modele::{jour_saisi, libelle_statut, lien_du_fragment, nombre_saisi};
use crate::noyau::temps::{date_complete, date_heure_paris};

/// Retour d'une action publique : (réussite, message).
type Retour = RwSignal<Option<(bool, String)>>;

fn dire(retour: Retour, r: Result<AccuseDto, ApiError>) -> bool {
    let ok = r.is_ok();
    retour.set(Some(match r {
        Ok(a) => (true, a.message),
        Err(e) => (false, e.message_utilisateur()),
    }));
    ok
}

#[component]
fn Message(retour: Retour) -> impl IntoView {
    view! {
        {move || retour.get().map(|(ok, texte)| view! {
            <Alerte niveau=if ok { Niveau::Succes } else { Niveau::Erreur } titre=texte/>
        })}
    }
}

/// Établissement (`?etab=`, labo seulement) et secret du lien (`#lien=`), lus dans le navigateur.
fn contexte() -> (
    RwSignal<Option<ClientAccueilPublic>>,
    RwSignal<Option<String>>,
) {
    let requete = use_query_map();
    let lieu = use_location();
    let client = RwSignal::new(None);
    let lien = RwSignal::new(None);
    Effect::new(move |_| {
        let etab = requete
            .with(|q| q.get("etab"))
            .and_then(|e| e.trim().parse::<Uuid>().ok());
        client.set(Some(ClientAccueilPublic {
            base: String::new(),
            etab,
        }));
        lien.set(lien_du_fragment(&lieu.hash.get()));
    });
    (client, lien)
}

fn options_creneaux(l: &[RdvCreneauDto]) -> Vec<(String, String)> {
    l.iter()
        .map(|c| (c.id.to_string(), date_heure_paris(c.debut)))
        .collect()
}

fn options_visite(l: &[PoCreneauPublicDto]) -> Vec<(String, String)> {
    l.iter()
        .filter(|c| c.places_restantes > 0)
        .map(|c| {
            (
                c.id.to_string(),
                format!(
                    "{} — {} ({} place(s))",
                    c.heure, c.cycle, c.places_restantes
                ),
            )
        })
        .collect()
}

fn premier(options: &[(String, String)]) -> String {
    options.first().map(|o| o.0.clone()).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Rendez-vous d'inscription
// ---------------------------------------------------------------------------

/// `/web/rendez-vous-inscription` (public).
#[component]
pub fn PageRendezVousInscription() -> impl IntoView {
    let (client, lien) = contexte();
    view! {
        <Title text="Rendez-vous d'inscription"/>
        <main id="contenu" class="page page--etroite">
            <h1>"Rendez-vous d'inscription"</h1>
            {move || match (client.get(), lien.get()) {
                (None, _) => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                (Some(c), Some(l)) => view! { <GererRendezVous client=c lien=l/> }.into_any(),
                (Some(c), None) => view! { <Reserver client=c/> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn Reserver(client: ClientAccueilPublic) -> impl IntoView {
    let famille = RwSignal::new(ClientPreinscription::new(""));
    let email = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let demande = RwSignal::new(None::<Uuid>);
    let espace = RwSignal::new(None::<RdvEspaceDto>);
    let retour: Retour = RwSignal::new(None);
    let etab = client.etab;
    let charger = move || {
        spawn_local(async move {
            match famille.get_untracked().espace_rendez_vous().await {
                Ok(e) => espace.set(Some(e)),
                Err(e) => retour.set(Some((false, e.message_utilisateur()))),
            }
        })
    };
    let demarrer = Callback::new(move |_| {
        spawn_local(async move {
            match famille
                .get_untracked()
                .demarrer(&email.get_untracked(), etab)
                .await
            {
                Ok(d) => {
                    demande.set(Some(d.demande_id));
                    retour.set(Some((true, d.message)));
                }
                Err(e) => retour.set(Some((false, e.message_utilisateur()))),
            }
        })
    });
    let verifier = Callback::new(move |_| {
        let Some(id) = demande.get_untracked() else {
            return;
        };
        spawn_local(async move {
            match famille
                .get_untracked()
                .verifier(id, &code.get_untracked())
                .await
            {
                Ok(verifie) => {
                    famille.set(verifie);
                    retour.set(None);
                    charger();
                }
                Err(e) => retour.set(Some((false, e.message_utilisateur()))),
            }
        })
    });
    let directions = {
        let client = client.clone();
        LocalResource::new(move || {
            let client = client.clone();
            async move { client.directions().await }
        })
    };
    view! {
        <Message retour=retour/>
        {move || match espace.get() {
            None => view! {
                <p>"Pour commencer, vérifiez votre adresse e-mail : un code vous est envoyé."</p>
                <ChampTexte id="rdv-email" libelle="Votre adresse e-mail" valeur=email genre="email" autocomplete="email" requis=true/>
                <Bouton on_click=demarrer>"Recevoir un code"</Bouton>
                {move || demande.get().map(|_| view! {
                    <ChampTexte id="rdv-code" libelle="Code reçu" valeur=code inputmode="numeric" autocomplete="one-time-code"/>
                    <Bouton on_click=verifier>"Vérifier"</Bouton>
                })}
            }.into_any(),
            Some(e) => match directions.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des créneaux…"/> }.into_any(),
                Some(Err(err)) => view! { <Alerte niveau=Niveau::Erreur titre=err.message_utilisateur()/> }.into_any(),
                Some(Ok(d)) => view! {
                    <Formulaire client=client.clone() famille=famille.get_untracked() espace=e directions=d retour=retour recharger=Callback::new(move |_| charger())/>
                }.into_any(),
            },
        }}
    }
}

#[component]
fn Formulaire(
    client: ClientAccueilPublic,
    famille: ClientPreinscription,
    espace: RdvEspaceDto,
    directions: Vec<RdvDirectionPubliqueDto>,
    retour: Retour,
    recharger: Callback<()>,
) -> impl IntoView {
    if directions.is_empty() {
        return view! { <p>"La prise de rendez-vous n'est pas ouverte pour le moment."</p> }
            .into_any();
    }
    let famille = StoredValue::new(famille);
    let client = StoredValue::new(client);
    let choix_directions: Vec<(String, String)> = directions
        .iter()
        .map(|d| (d.code.clone(), d.libelle.clone()))
        .collect();
    let direction = RwSignal::new(premier(&choix_directions));
    let directions = StoredValue::new(directions);
    let mut choix_dossiers = vec![(String::new(), "Sans dossier déposé".to_string())];
    choix_dossiers.extend(
        espace
            .dossiers
            .iter()
            .map(|d| (d.id.to_string(), format!("{} ({})", d.eleve, d.niveau))),
    );
    let dossier = RwSignal::new(
        espace
            .dossiers
            .first()
            .map(|d| d.id.to_string())
            .unwrap_or_default(),
    );
    let creneau = RwSignal::new(String::new());
    let creneaux = LocalResource::new(move || {
        let code = direction.get();
        let client = client.get_value();
        async move { client.creneaux(&code).await }
    });
    // Dossier exigé par la direction et aucun choisi : rien à réserver, autant le dire avant de faire saisir.
    let bloque = Memo::new(move |_| {
        dossier.get().is_empty()
            && directions.with_value(|l| {
                l.iter()
                    .any(|d| d.code == direction.get() && d.dossier_obligatoire)
            })
    });
    let s = |_: ()| RwSignal::new(String::new());
    let (responsable, telephone, prenom, nom, naissance, niveau, regime, origine) =
        (s(()), s(()), s(()), s(()), s(()), s(()), s(()), s(()));
    let reserver = Callback::new(move |_| {
        let choisi = creneau.get_untracked().parse::<Uuid>().ok().or_else(|| {
            creneaux
                .get_untracked()
                .and_then(|r| r.ok())
                .and_then(|l| l.first().map(|c| c.id))
        });
        let Some(creneau_id) = choisi else {
            retour.set(Some((false, "Choisissez un créneau.".into())));
            return;
        };
        let corps = RdvReserverBody {
            direction: direction.get_untracked(),
            creneau_id,
            dossier_id: dossier.get_untracked().parse().ok(),
            responsable_nom: responsable.get_untracked(),
            telephone: telephone.get_untracked(),
            eleve_prenom: prenom.get_untracked(),
            eleve_nom: nom.get_untracked(),
            eleve_naissance: jour_saisi(&naissance.get_untracked()),
            niveau: niveau.get_untracked(),
            regime: regime.get_untracked(),
            etablissement_origine: origine.get_untracked(),
        };
        spawn_local(async move {
            if dire(
                retour,
                famille.get_value().reserver_rendez_vous(&corps).await,
            ) {
                recharger.run(());
            } else {
                // Le créneau vient peut-être d'être pris : la liste se relit.
                creneaux.refetch();
            }
        })
    });
    view! {
        {(!espace.rendez_vous.is_empty()).then(|| view! {
            <section aria-labelledby="rdv-miens">
                <h2 id="rdv-miens">"Vos rendez-vous"</h2>
                <ul>{espace.rendez_vous.iter().map(|r| view! {
                    <li>{format!("{} — {} — {} : {}", date_heure_paris(r.debut), r.libelle, r.eleve, libelle_statut(&r.statut))}</li>
                }).collect_view()}</ul>
                <p>"Pour déplacer ou annuler, utilisez le lien reçu par courriel."</p>
            </section>
        })}
        <h2>"Prendre un rendez-vous"</h2>
        <Selection id="rdv-direction" libelle="Établissement" valeur=direction options=choix_directions/>
        {move || directions.with_value(|l| l.iter().find(|d| d.code == direction.get()).map(|d| view! {
            <p>{d.texte_accueil.clone()}</p>
            <p>{format!("{} {} {}", d.lieu, d.adresse, d.telephone)}</p>
            {d.dossier_obligatoire.then(|| view! {
                <p>"Un dossier de préinscription est demandé avant le rendez-vous : "<a href="/web/preinscription">"le déposer"</a>"."</p>
            })}
        }))}
        <Selection id="rdv-dossier" libelle="Pour quel enfant" valeur=dossier options=choix_dossiers/>
        {move || bloque.get().then(|| view! {
            <p>"Choisissez le dossier de votre enfant ci-dessus, ou déposez d'abord sa préinscription."</p>
        })}
        <div hidden=move || bloque.get()><div class="pile">
        {move || dossier.get().is_empty().then(|| view! {
            <ChampTexte id="rdv-prenom" libelle="Prénom de l'enfant" valeur=prenom/>
            <ChampTexte id="rdv-nom" libelle="Nom de l'enfant" valeur=nom/>
            <ChampTexte id="rdv-naissance" libelle="Date de naissance" valeur=naissance genre="date"/>
            <ChampTexte id="rdv-niveau" libelle="Niveau demandé" valeur=niveau/>
        })}
        <ChampTexte id="rdv-regime" libelle="Régime souhaité (externe, demi-pension, internat)" valeur=regime/>
        <ChampTexte id="rdv-origine" libelle="Établissement actuel" valeur=origine/>
        <ChampTexte id="rdv-responsable" libelle="Votre nom" valeur=responsable autocomplete="name"/>
        <ChampTexte id="rdv-tel" libelle="Votre téléphone" valeur=telephone genre="tel" autocomplete="tel"/>
        {move || match creneaux.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des créneaux…"/> }.into_any(),
            Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun créneau libre pour le moment."</p> }.into_any(),
            Some(Ok(l)) => {
                let options = options_creneaux(&l);
                creneau.set(premier(&options));
                view! {
                    <Selection id="rdv-creneau" libelle="Créneau" valeur=creneau options=options/>
                    <Bouton on_click=reserver>"Réserver ce créneau"</Bouton>
                }.into_any()
            }
        }}
        </div></div>
    }
    .into_any()
}

#[component]
fn GererRendezVous(client: ClientAccueilPublic, lien: String) -> impl IntoView {
    let client = StoredValue::new(client);
    let lien = StoredValue::new(lien);
    let retour: Retour = RwSignal::new(None);
    let creneau = RwSignal::new(String::new());
    let rdv = LocalResource::new(move || {
        let (c, l) = (client.get_value(), lien.get_value());
        async move {
            let rdv = c.mon_rendez_vous(&l).await?;
            let libres = c.creneaux(&rdv.direction).await.unwrap_or_default();
            Ok::<_, ApiError>((rdv, libres))
        }
    });
    let agir = move |geste: &'static str| {
        Callback::new(move |_| {
            spawn_local(async move {
                let r = client
                    .get_value()
                    .geste_rendez_vous(&lien.get_value(), geste)
                    .await;
                if dire(retour, r) {
                    rdv.refetch();
                }
            })
        })
    };
    let deplacer = Callback::new(move |_| {
        let Ok(id) = creneau.get_untracked().parse::<Uuid>() else {
            retour.set(Some((false, "Choisissez un créneau.".into())));
            return;
        };
        spawn_local(async move {
            let r = client
                .get_value()
                .deplacer_rendez_vous(&lien.get_value(), id)
                .await;
            if dire(retour, r) {
                rdv.refetch();
            }
        })
    });
    view! {
        <Message retour=retour/>
        {move || match rdv.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de votre rendez-vous…"/> }.into_any(),
            Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
            Some(Ok((r, libres))) => {
                let vivant = r.statut == "confirme" || r.statut == "a_replanifier";
                let options = options_creneaux(&libres);
                creneau.set(premier(&options));
                view! {
                    <p>{format!("{} — {} — {}", r.libelle, r.eleve, libelle_statut(&r.statut))}</p>
                    <p>{format!("Le {}", date_heure_paris(r.debut))}</p>
                    <p>{format!("{} {} {}", r.lieu, r.adresse, r.telephone)}</p>
                    {(r.statut == "confirme" && !r.reconfirme).then(|| view! {
                        <Bouton on_click=agir("reconfirmer")>"Je confirme ma venue"</Bouton>
                    })}
                    {(vivant && !libres.is_empty()).then(|| view! {
                        <Selection id="rdv-nouveau" libelle="Autre créneau" valeur=creneau options=options/>
                        <Bouton variante=Variante::Secondaire on_click=deplacer>"Choisir ce créneau"</Bouton>
                    })}
                    {vivant.then(|| view! {
                        <Bouton variante=Variante::Discret on_click=agir("annuler")>"Annuler le rendez-vous"</Bouton>
                    })}
                }.into_any()
            }
        }}
    }
}

// ---------------------------------------------------------------------------
// Portes ouvertes
// ---------------------------------------------------------------------------

/// `/web/portes-ouvertes` (public).
#[component]
pub fn PagePortesOuvertes() -> impl IntoView {
    let (client, lien) = contexte();
    view! {
        <Title text="Portes ouvertes"/>
        <main id="contenu" class="page page--etroite">
            <h1>"Portes ouvertes"</h1>
            {move || match (client.get(), lien.get()) {
                (None, _) => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                (Some(c), Some(l)) => view! { <GererVisite client=c lien=l/> }.into_any(),
                (Some(c), None) => view! { <InscriptionVisite client=c/> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn InscriptionVisite(client: ClientAccueilPublic) -> impl IntoView {
    let client = StoredValue::new(client);
    let retour: Retour = RwSignal::new(None);
    let page = LocalResource::new(move || {
        let c = client.get_value();
        async move { c.portes_ouvertes().await }
    });
    let s = |_: ()| RwSignal::new(String::new());
    let (creneau, nom, prenom, email, telephone, personnes, niveau, piege) =
        (s(()), s(()), s(()), s(()), s(()), s(()), s(()), s(()));
    personnes.set("1".into());
    let envoyer = Callback::new(move |_| {
        let Ok(creneau_id) = creneau.get_untracked().parse::<Uuid>() else {
            retour.set(Some((false, "Choisissez un créneau.".into())));
            return;
        };
        let corps = PoInscriptionBody {
            creneau_id,
            nom: nom.get_untracked(),
            prenom: prenom.get_untracked(),
            email: email.get_untracked(),
            telephone: telephone.get_untracked(),
            nb_personnes: nombre_saisi(&personnes.get_untracked(), 1),
            niveau_enfant: niveau.get_untracked(),
            site_web: piege.get_untracked(),
            prevenir: false,
        };
        spawn_local(async move {
            if dire(retour, client.get_value().inscrire_visite(&corps).await) {
                page.refetch();
            }
        })
    });
    view! {
        <Message retour=retour/>
        {move || match page.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
            Some(Ok(None)) => view! { <p>"Aucune journée portes ouvertes n'est annoncée pour le moment."</p> }.into_any(),
            Some(Ok(Some(p))) => {
                let options = options_visite(&p.creneaux);
                let complet = options.is_empty();
                if creneau.get_untracked().is_empty() {
                    creneau.set(premier(&options));
                }
                view! {
                    <h2>{p.titre.clone()}</h2>
                    <p>{date_complete(p.jour)}</p>
                    <p>{p.texte_accueil.clone()}</p>
                    <p>{format!("{} {}", p.adresse, p.telephone)}</p>
                    {(!p.plan_url.is_empty()).then(|| view! {
                        <p><a href=p.plan_url.clone() rel="noopener noreferrer" target="_blank">"Plan d'accès (nouvel onglet)"</a></p>
                    })}
                    {if complet {
                        view! { <p>"Tous les créneaux sont complets."</p> }.into_any()
                    } else {
                        view! {
                            <Selection id="po-creneau" libelle="Créneau" valeur=creneau options=options requis=true/>
                            <ChampTexte id="po-nom" libelle="Nom" valeur=nom autocomplete="family-name" requis=true/>
                            <ChampTexte id="po-prenom" libelle="Prénom" valeur=prenom autocomplete="given-name"/>
                            <ChampTexte id="po-email" libelle="Adresse e-mail" valeur=email genre="email" autocomplete="email" requis=true/>
                            <ChampTexte id="po-tel" libelle="Téléphone (facultatif)" valeur=telephone genre="tel" autocomplete="tel"/>
                            <ChampTexte id="po-nb" libelle=format!("Nombre de personnes ({} au plus)", p.max_personnes) valeur=personnes genre="number"/>
                            <ChampTexte id="po-niveau" libelle="Classe envisagée pour votre enfant (facultatif)" valeur=niveau/>
                            // Piège à robots : invisible et hors du parcours clavier.
                            <input type="text" name="site_web" class="ui-sr" tabindex="-1" autocomplete="off" aria-hidden="true" aria-label="Ne pas remplir"
                                prop:value=move || piege.get() on:input=move |ev| piege.set(event_target_value(&ev))/>
                            <p>"Ces informations servent seulement à organiser votre visite."</p>
                            <Bouton on_click=envoyer>"S'inscrire"</Bouton>
                        }.into_any()
                    }}
                }.into_any()
            }
        }}
    }
}

#[component]
fn GererVisite(client: ClientAccueilPublic, lien: String) -> impl IntoView {
    let client = StoredValue::new(client);
    let lien = StoredValue::new(lien);
    let retour: Retour = RwSignal::new(None);
    let creneau = RwSignal::new(String::new());
    let note = RwSignal::new("8".to_string());
    let commentaire = RwSignal::new(String::new());
    let visite = LocalResource::new(move || {
        let (c, l) = (client.get_value(), lien.get_value());
        async move { c.ma_visite(&l).await }
    });
    let apres = move |r: Result<AccuseDto, ApiError>| {
        if dire(retour, r) {
            visite.refetch();
        }
    };
    let changer = Callback::new(move |_| {
        let Ok(id) = creneau.get_untracked().parse::<Uuid>() else {
            retour.set(Some((false, "Choisissez un créneau.".into())));
            return;
        };
        spawn_local(async move {
            apres(
                client
                    .get_value()
                    .changer_visite(&lien.get_value(), id)
                    .await,
            )
        })
    });
    let annuler = Callback::new(move |_| {
        spawn_local(
            async move { apres(client.get_value().annuler_visite(&lien.get_value()).await) },
        )
    });
    let donner = Callback::new(move |_| {
        let corps = PoAvisBody {
            jeton: lien.get_value(),
            note: nombre_saisi(&note.get_untracked(), 8).clamp(0, 10) as i16,
            commentaire: commentaire.get_untracked(),
        };
        spawn_local(async move { apres(client.get_value().avis_visite(&corps).await) })
    });
    view! {
        <Message retour=retour/>
        {move || match visite.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de votre inscription…"/> }.into_any(),
            Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
            Some(Ok(v)) => {
                let options = options_visite(&v.creneaux);
                creneau.set(premier(&options));
                let inscrit = v.statut == "inscrit" && !v.avis_attendu;
                view! {
                    <p>{format!("{} — {} à {} ({}) : {}", v.titre, date_complete(v.jour), v.heure, v.cycle, libelle_statut(&v.statut))}</p>
                    <p>{format!("{} {}", v.adresse, v.telephone)}</p>
                    // Image tracée par le serveur, à présenter à l'accueil le jour venu.
                    {v.qr_svg.clone().map(|svg| view! {
                        <figure>
                            <div style="max-width: 14rem" inner_html=svg></div>
                            <figcaption>"Présentez ce code à l'accueil le jour de votre visite."</figcaption>
                        </figure>
                    })}
                    {inscrit.then(|| view! {
                        <Selection id="po-autre" libelle="Autre créneau" valeur=creneau options=options/>
                        <Bouton variante=Variante::Secondaire on_click=changer>"Changer de créneau"</Bouton>
                        <Bouton variante=Variante::Discret on_click=annuler>"Annuler mon inscription"</Bouton>
                    })}
                    {v.avis_attendu.then(|| view! {
                        <h2>"Votre avis"</h2>
                        <ChampTexte id="po-note" libelle="Note de 0 à 10" valeur=note genre="number"/>
                        <ZoneTexte id="po-commentaire" libelle="Commentaire (facultatif)" valeur=commentaire/>
                        <Bouton on_click=donner>"Envoyer mon avis"</Bouton>
                    })}
                }.into_any()
            }
        }}
    }
}
